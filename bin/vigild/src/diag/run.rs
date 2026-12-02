use std::io::IsTerminal;
use std::path::Path;
use std::time::Duration;

use vigil_config::{Installation, Layout};
use vigil_model::{AgentStatus, CollectorState, Request};

use super::options::Options;
use super::probe::exchange;
use super::report::{Agent, Collector, Report, save};
use super::{environment, journal};

pub fn run(options: &Options) -> Result<bool, String> {
    let report = collect(options);
    let passed = report.passed();
    let text = if options.json {
        serde_json::to_string_pretty(&report)
            .map(|text| format!("{text}\n"))
            .map_err(|error| error.to_string())?
    } else if options.output.is_none()
        && !options.no_color
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").as_deref() != Ok("dumb")
        && std::io::stdout().is_terminal()
    {
        report.colored_text()
    } else {
        report.text()
    };
    save(options.output.as_deref(), text.as_bytes())?;
    Ok(passed)
}

pub fn collect(options: &Options) -> Report {
    let account = crate::helpers::account::this();
    let layout = Layout::for_account(Installation::here(), &account);
    let configuration = options
        .config
        .clone()
        .unwrap_or_else(crate::wizard::default_path);
    let config = crate::config::load(&configuration);
    let socket = options
        .socket
        .clone()
        .or_else(|| {
            config
                .as_ref()
                .ok()
                .map(|config| config.socket_path.clone())
        })
        .unwrap_or_else(|| {
            layout
                .as_ref()
                .map(|layout| layout.socket.clone())
                .unwrap_or_else(|_| Installation::here().socket.into())
        });
    let mut report = Report {
        format_version: 1,
        collected_at: crate::helpers::rfc3339::now(),
        version: env!("CARGO_PKG_VERSION").into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        uid: account.uid,
        configuration,
        socket,
        timeout_seconds: options.timeout,
        environment: Default::default(),
        agent: None,
        probes: Vec::new(),
        journal: journal::Journal::pending(options.journal_lines),
        warnings: Vec::new(),
        next_steps: Vec::new(),
    };
    report.environment = environment::collect(Path::new(&report.socket));
    if config.is_err() {
        report.warnings.push("Configuration could not be loaded; testing the explicit or installation-default socket.".into());
    }
    let timeout = Duration::from_secs(u64::from(options.timeout));
    let mut observed = None;
    for round in 1..=options.repeat {
        let status = exchange(
            Path::new(&report.socket),
            round,
            "status",
            &[Request::Status],
            timeout,
        );
        if let Some(agent) = status.agent {
            observed = Some(agent);
        }
        let reachable = status.probe.failure.is_none();
        report.probes.push(status.probe);
        if reachable {
            let mut cases = vec![
                (
                    "findings-small".to_string(),
                    vec![Request::Findings { limit: Some(1) }],
                ),
                (
                    "findings-all".to_string(),
                    vec![Request::Findings { limit: None }],
                ),
                (
                    "ui-home".to_string(),
                    vec![Request::Status, Request::Findings { limit: None }],
                ),
            ];
            if let Some(agent) = &observed {
                for collector in agent
                    .collectors
                    .iter()
                    .filter(|collector| collector.state != CollectorState::Off)
                {
                    let snapshot = Request::Snapshot {
                        collector: collector.name.clone(),
                    };
                    cases.push((
                        format!("snapshot-{}", collector.name),
                        vec![snapshot.clone()],
                    ));
                    cases.push((
                        format!("ui-{}", collector.name),
                        vec![Request::Status, Request::Findings { limit: None }, snapshot],
                    ));
                }
            }
            for (name, requests) in cases {
                report.probes.push(
                    exchange(Path::new(&report.socket), round, &name, &requests, timeout).probe,
                );
            }
        }
        if round < options.repeat {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    let pid = report.probes.iter().find_map(|probe| probe.peer_pid);
    if let Some(pid) = pid {
        environment::process(pid, &mut report.environment);
    }
    if let Some(agent) = observed {
        record_agent(agent, &mut report);
    }
    report.journal = journal::collect(options.no_journal, options.journal_lines);
    if report.journal.error.is_some()
        || report.journal.truncated
        || !report.journal.stderr.is_empty()
    {
        report.warnings.push("Service journal collection was incomplete; see the journal section for details. Protocol probes are unaffected.".into());
    }
    if report.passed() {
        report.next_steps.push("No failure reproduced in these rounds. For intermittent errors rerun with --repeat 20 while the UI is failing.".into());
    } else {
        report.next_steps.push("Inspect FAIL entries: stage, query, errno and timeout distinguish connect failures from delayed or invalid replies.".into());
        report.next_steps.push("Inspect the included service journal. If journal access was denied, run vigild diag as the service account or root; on macOS use the agent log.".into());
    }
    report
}

fn record_agent(agent: AgentStatus, report: &mut Report) {
    if agent.version != report.version {
        report.warnings.push(format!(
            "Version mismatch: diagnostic binary {}, running agent {}",
            report.version, agent.version
        ));
    }
    for collector in &agent.collectors {
        if collector.state.is_trouble() {
            report.warnings.push(format!(
                "Collector {} reports {}; inspect its service journal for the cause",
                collector.name, collector.state
            ));
        }
    }
    report.agent = Some(Agent {
        version: agent.version,
        started_at: agent.started_at,
        findings_retained: agent.findings.retained,
        collectors: agent
            .collectors
            .into_iter()
            .map(|collector| Collector {
                name: collector.name,
                state: collector.state.to_string(),
                items: collector.items,
                duration_ms: collector.duration_ms,
                failures: collector.failures,
            })
            .collect(),
    });
}
