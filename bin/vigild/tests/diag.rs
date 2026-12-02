use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

#[test]
fn diagnostics_write_a_private_machine_readable_failure_report_even_when_the_agent_is_absent() {
    let root = std::env::temp_dir().join(format!("vigil-diag-cli-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let report = root.join("report.json");
    let socket = root.join("missing.sock");
    let output = Command::new(env!("CARGO_BIN_EXE_vigild"))
        .args([
            "diag",
            "--repeat",
            "1",
            "--json",
            "--no-journal",
            "--socket",
        ])
        .arg(&socket)
        .arg("--output")
        .arg(&report)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.is_empty());
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(json["format_version"], 1);
    assert_eq!(json["journal"]["status"], "disabled");
    assert_eq!(json["probes"][0]["failure"]["stage"], "connect");
    assert_eq!(
        fs::metadata(&report).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let repeated = Command::new(env!("CARGO_BIN_EXE_vigild"))
        .args([
            "diag",
            "--repeat",
            "1",
            "--json",
            "--no-journal",
            "--socket",
        ])
        .arg(&socket)
        .arg("--output")
        .arg(&report)
        .output()
        .unwrap();
    assert_eq!(repeated.status.code(), Some(1));
    assert!(!repeated.stderr.is_empty());
    assert_eq!(
        json,
        serde_json::from_slice::<serde_json::Value>(&fs::read(&report).unwrap()).unwrap()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn diagnostic_help_explains_the_report_and_the_deadlines() {
    let output = Command::new(env!("CARGO_BIN_EXE_vigild"))
        .args(["diag", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    for option in [
        "--socket",
        "--config",
        "--repeat",
        "--timeout",
        "--json",
        "--no-color",
        "--journal-lines",
        "--no-journal",
        "--output",
        "0600",
    ] {
        assert!(help.contains(option), "{help}");
    }
}
