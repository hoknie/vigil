use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const MAXIMUM_BYTES: u64 = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);

pub fn ask(program: &Path, arguments: &[&str]) -> Result<String, String> {
    let started = Instant::now();
    let mut command = Command::new(program);
    command
        .args(["--readonly", "--connect", "qemu:///system"])
        .args(arguments)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = loop {
        match command.spawn() {
            Ok(child) => break child,
            Err(error)
                if error.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && started.elapsed() < TIMEOUT =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(format!("could not start virsh: {error}")),
        }
    };
    let output = child.stdout.take().ok_or("virsh has no output pipe")?;
    let (sender, receiver) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = output
            .take(MAXIMUM_BYTES + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = sender.send(result);
    });
    let result = loop {
        match receiver.try_recv() {
            Ok(Ok(bytes)) if bytes.len() as u64 <= MAXIMUM_BYTES => break Ok(bytes),
            Ok(_) => break Err("virsh output is unreadable or exceeds 2 MiB".to_string()),
            Err(mpsc::TryRecvError::Disconnected) => {
                break Err("virsh output reader stopped".to_string());
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if started.elapsed() >= TIMEOUT {
            break Err("virsh timed out".to_string());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    if result.is_err() {
        let _ = child.kill();
    }
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if started.elapsed() < TIMEOUT => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break Err("virsh did not finish within ten seconds");
            }
        }
    };
    if result.is_ok() {
        let _ = reader.join();
    }
    let bytes = result?;
    if !status?.success() {
        return Err("virsh refused the read-only request".into());
    }
    String::from_utf8(bytes).map_err(|_| "virsh output is not UTF-8".into())
}
