use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use serde::Serialize;

use super::journal::Journal;

#[derive(Debug, Serialize)]
pub struct Report {
    pub format_version: u32,
    pub collected_at: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub uid: u32,
    pub configuration: String,
    pub socket: String,
    pub timeout_seconds: u16,
    pub environment: BTreeMap<String, String>,
    pub agent: Option<Agent>,
    pub probes: Vec<Probe>,
    pub journal: Journal,
    pub warnings: Vec<String>,
    pub next_steps: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Agent {
    pub version: String,
    pub started_at: String,
    pub findings_retained: usize,
    pub collectors: Vec<Collector>,
}

#[derive(Debug, Serialize)]
pub struct Collector {
    pub name: String,
    pub state: String,
    pub items: usize,
    pub duration_ms: Option<u64>,
    pub failures: u64,
}

#[derive(Debug, Serialize)]
pub struct Probe {
    pub round: u16,
    pub case: String,
    pub connect_ms: f64,
    pub send_ms: f64,
    pub total_ms: f64,
    pub peer_pid: Option<u32>,
    pub replies: Vec<Reply>,
    pub failure: Option<Failure>,
}

#[derive(Debug, Serialize)]
pub struct Reply {
    pub query: String,
    pub bytes: usize,
    pub read_ms: f64,
    pub decode_ms: f64,
}

#[derive(Debug, Serialize)]
pub struct Failure {
    pub stage: String,
    pub query: Option<String>,
    pub kind: String,
    pub os_error: Option<i32>,
    pub timed_out: bool,
    pub message: String,
}

impl Report {
    pub fn passed(&self) -> bool {
        !self.probes.is_empty() && self.probes.iter().all(|probe| probe.failure.is_none())
    }

    pub fn text(&self) -> String {
        self.render(false)
    }

    pub fn colored_text(&self) -> String {
        self.render(true)
    }

    fn render(&self, color: bool) -> String {
        let rule = "─".repeat(72);
        let mut lines = vec![
            rule.clone(),
            format!("vigild diag {} — {}", self.version, self.collected_at),
            format!("{} / {} / uid {}", self.os, self.arch, self.uid),
            rule.clone(),
            format!("Configuration: {}", self.configuration),
            format!("Socket: {}", self.socket),
            format!(
                "I/O deadline: {}s; maximum response: 64 MiB",
                self.timeout_seconds
            ),
            rule.clone(),
        ];
        for (key, value) in &self.environment {
            lines.push(format!("{key}: {value}"));
        }
        if let Some(agent) = &self.agent {
            lines.push(format!(
                "Agent: {} (started {}), {} retained findings",
                agent.version, agent.started_at, agent.findings_retained
            ));
            for collector in &agent.collectors {
                lines.push(format!(
                    "  {}: {}, {} items, last reading {:?} ms, {} failures",
                    collector.name,
                    collector.state,
                    collector.items,
                    collector.duration_ms,
                    collector.failures
                ));
            }
        }
        lines.push(rule.clone());
        for probe in &self.probes {
            lines.push(format!(
                "{} round {} / {}: {:.2} ms (connect {:.2}, send {:.2})",
                if probe.failure.is_none() {
                    "PASS"
                } else {
                    "FAIL"
                },
                probe.round,
                probe.case,
                probe.total_ms,
                probe.connect_ms,
                probe.send_ms
            ));
            for reply in &probe.replies {
                let label = if color {
                    format!("\x1b[1m{}:\x1b[0m", reply.query)
                } else {
                    format!("{}:", reply.query)
                };
                lines.push(format!(
                    "  {} {} bytes, read {:.2} ms, decode {:.2} ms",
                    label, reply.bytes, reply.read_ms, reply.decode_ms
                ));
            }
            if let Some(failure) = &probe.failure {
                lines.push(format!(
                    "  {} / {}: {} (kind {}, errno {:?}, timeout {})",
                    failure.stage,
                    failure.query.as_deref().unwrap_or("connection"),
                    failure.message,
                    failure.kind,
                    failure.os_error,
                    failure.timed_out
                ));
            }
        }
        lines.push(rule);
        lines.push(format!(
            "Journal: {} — {} (last {} entries, {:.2} ms)",
            self.journal.unit,
            self.journal.status,
            self.journal.lines_requested,
            self.journal.elapsed_ms
        ));
        for line in self.journal.output.lines() {
            lines.push(format!("  | {line}"));
        }
        for line in self.journal.stderr.lines() {
            lines.push(format!("  journalctl stderr: {line}"));
        }
        if let Some(error) = &self.journal.error {
            lines.push(format!("  journalctl: {error}"));
        }
        for warning in &self.warnings {
            lines.push(format!("WARN: {warning}"));
        }
        lines.push(format!(
            "Result: {}",
            if self.passed() {
                "all protocol probes passed"
            } else {
                "one or more protocol probes failed"
            }
        ));
        for step in &self.next_steps {
            lines.push(format!("Next: {step}"));
        }
        if color {
            for line in &mut lines {
                if line.starts_with(' ') || line.is_empty() {
                    continue;
                }
                let (length, ansi) = if line.starts_with('─') {
                    (line.len(), "2;36")
                } else if line.starts_with("vigild diag ") {
                    (line.len(), "1;96")
                } else if let Some((prefix, ansi)) = [
                    ("PASS", "32"),
                    ("FAIL", "31"),
                    ("WARN:", "33"),
                    ("Next:", "36"),
                    ("Result:", if self.passed() { "32" } else { "31" }),
                ]
                .into_iter()
                .find(|(prefix, _)| line.starts_with(prefix))
                {
                    (prefix.len(), ansi)
                } else if let Some(colon) = line.find(':') {
                    (colon + 1, "1;96")
                } else {
                    continue;
                };
                let (key, value) = line.split_at(length);
                *line = format!("\x1b[{ansi}m{key}\x1b[0m{value}");
            }
        }
        lines.push(String::new());
        lines.join("\n")
    }
}

pub fn save(path: Option<&Path>, bytes: &[u8]) -> Result<(), String> {
    match path {
        Some(path) => OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(|error| format!("{}: {error}", path.display())),
        None => std::io::stdout()
            .lock()
            .write_all(bytes)
            .map_err(|error| error.to_string()),
    }
}
