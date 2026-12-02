use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

const MAX_OUTPUT: usize = 256 * 1024;
const MAX_STDERR: usize = 16 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Serialize)]
pub struct Journal {
    pub unit: String,
    pub lines_requested: u16,
    pub status: String,
    pub program: Option<String>,
    pub elapsed_ms: f64,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub truncated: bool,
    pub output: String,
    pub stderr: String,
    pub error: Option<String>,
}

impl Journal {
    pub fn pending(lines: u16) -> Self {
        Self {
            unit: "vigild.service".into(),
            lines_requested: lines,
            status: "pending".into(),
            program: None,
            elapsed_ms: 0.0,
            exit_code: None,
            timed_out: false,
            truncated: false,
            output: String::new(),
            stderr: String::new(),
            error: None,
        }
    }
}

pub fn collect(disabled: bool, lines: u16) -> Journal {
    let mut journal = Journal::pending(lines);
    if disabled {
        journal.status = "disabled".into();
    } else if !cfg!(target_os = "linux") {
        journal.status = "not_supported".into();
    } else if let Some(program) = ["/usr/bin/journalctl", "/bin/journalctl"]
        .iter()
        .find(|path| Path::new(path).is_file())
    {
        let count = lines.to_string();
        journal = capture(
            Path::new(program),
            &[
                "--unit=vigild.service",
                "--lines",
                &count,
                "--no-pager",
                "--output=short-iso",
            ],
            lines,
            TIMEOUT,
        );
    } else {
        journal.status = "unavailable".into();
        journal.error = Some("journalctl was not found in /usr/bin or /bin".into());
    }
    journal
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn capture(program: &Path, arguments: &[&str], lines: u16, timeout: Duration) -> Journal {
    let started = Instant::now();
    let mut journal = Journal::pending(lines);
    journal.program = Some(program.display().to_string());
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let result = read_command(
        program,
        arguments,
        timeout,
        &mut stdout,
        &mut stderr,
        &mut journal,
    );
    journal.elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    if let Err(error) = result {
        journal.error = Some(error.to_string());
        journal.timed_out = error.kind() == io::ErrorKind::TimedOut;
        journal.status = if journal.timed_out {
            "timed_out"
        } else if journal.truncated {
            "truncated"
        } else {
            "unavailable"
        }
        .into();
    }
    stdout.truncate(MAX_OUTPUT);
    stderr.truncate(MAX_STDERR);
    journal.output = printable(&stdout);
    journal.stderr = printable(&stderr);
    if journal.status == "ok"
        && (journal.output.trim().is_empty() || journal.output.trim() == "-- No entries --")
    {
        journal.status = "empty".into();
    }
    journal
}

fn read_command(
    program: &Path,
    arguments: &[&str],
    timeout: Duration,
    stdout: &mut Vec<u8>,
    stderr: &mut Vec<u8>,
    journal: &mut Journal,
) -> io::Result<()> {
    let mut child = Running(
        Command::new(program)
            .args(arguments)
            .env("LC_ALL", "C")
            .env("SYSTEMD_COLORS", "0")
            .env("SYSTEMD_PAGER", "")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?,
    );
    let mut output = child
        .0
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("journalctl has no output pipe"))?;
    let mut errors = child
        .0
        .stderr
        .take()
        .ok_or_else(|| io::Error::other("journalctl has no error pipe"))?;
    nonblocking(&output)?;
    nonblocking(&errors)?;
    let deadline = Instant::now() + timeout;
    loop {
        let output_closed = drain(&mut output, stdout, MAX_OUTPUT)?;
        let errors_closed = drain(&mut errors, stderr, MAX_STDERR)?;
        if stdout.len() > MAX_OUTPUT || stderr.len() > MAX_STDERR {
            journal.truncated = true;
            return Err(io::Error::other(
                "journalctl output exceeded the 256 KiB stdout or 16 KiB stderr limit; collection stopped",
            ));
        }
        if let Some(status) = child.0.try_wait()? {
            journal.exit_code = status.code();
            if output_closed && errors_closed {
                journal.status = if status.success() { "ok" } else { "failed" }.into();
                if !status.success() {
                    journal.error = Some(format!("journalctl exited with {status}"));
                }
                return Ok(());
            }
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "journalctl exceeded its collection deadline and was stopped",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn nonblocking(pipe: &impl AsRawFd) -> io::Result<()> {
    let fd = pipe.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn drain(reader: &mut impl Read, into: &mut Vec<u8>, limit: usize) -> io::Result<bool> {
    let mut buffer = [0; 8192];
    while into.len() <= limit {
        match reader.read(&mut buffer) {
            Ok(0) => return Ok(true),
            Ok(count) => into.extend_from_slice(&buffer[..count.min(limit + 1 - into.len())]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

fn printable(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .chars()
        .filter(|character| !character.is_control() || matches!(character, '\n' | '\t'))
        .collect()
}

#[cfg(test)]
#[path = "journal_tests.rs"]
mod tests;
