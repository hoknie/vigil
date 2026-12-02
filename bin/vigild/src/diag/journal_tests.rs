use std::path::Path;
use std::time::Duration;

use super::{MAX_OUTPUT, MAX_STDERR, capture, collect};

#[test]
fn journal_capture_keeps_timestamped_messages_and_removes_terminal_control_characters() {
    let result = capture(
        Path::new("/bin/sh"),
        &[
            "-c",
            "printf '2026-12-02T22:00:00+0300 host vigild[42]: ready\\n\\033[31mmessage\\033[0m\\n'",
        ],
        200,
        Duration::from_secs(2),
    );
    assert_eq!(result.status, "ok");
    assert_eq!(result.exit_code, Some(0));
    assert!(result.output.contains("vigild[42]: ready"));
    assert!(!result.output.contains('\x1b'));
    assert!(!result.truncated);
}

#[test]
fn journalctl_stderr_and_failure_are_kept_in_the_report() {
    let result = capture(
        Path::new("/bin/sh"),
        &["-c", "printf 'permission denied\\n' >&2; exit 1"],
        200,
        Duration::from_secs(2),
    );
    assert_eq!(result.status, "failed");
    assert_eq!(result.exit_code, Some(1));
    assert!(result.stderr.contains("permission denied"));
    assert!(result.error.is_some());
}

#[test]
fn a_missing_journal_program_is_reported_without_aborting_diagnostics() {
    let result = capture(
        Path::new("/nonexistent/vigil-diag-journalctl"),
        &[],
        200,
        Duration::from_secs(1),
    );
    assert_eq!(result.status, "unavailable");
    assert!(result.error.is_some());
    assert!(result.output.is_empty());
}

#[test]
fn a_hanging_journal_command_is_stopped_and_its_partial_output_is_retained() {
    let result = capture(
        Path::new("/bin/sh"),
        &["-c", "printf 'before timeout\\n'; exec /bin/sleep 10"],
        200,
        Duration::from_millis(200),
    );
    assert_eq!(result.status, "timed_out");
    assert!(result.timed_out);
    assert!(result.output.contains("before timeout"));
}

#[test]
fn large_output_on_both_pipes_is_capped_without_waiting_on_a_full_pipe() {
    let script = "i=0; while [ $i -lt 20000 ]; do printf 'abcdefghijklmnopqrstuvwxyz0123456789\\n'; printf 'stderr message\\n' >&2; i=$((i+1)); done";
    let result = capture(
        Path::new("/bin/sh"),
        &["-c", script],
        1000,
        Duration::from_secs(2),
    );
    assert_eq!(result.status, "truncated");
    assert!(result.truncated);
    assert!(result.output.len() <= MAX_OUTPUT);
    assert!(result.stderr.len() <= MAX_STDERR);
    assert!(!result.timed_out);
}

#[test]
fn an_empty_successful_journal_is_distinct_from_a_missing_program() {
    let result = capture(
        Path::new("/bin/sh"),
        &["-c", "exit 0"],
        200,
        Duration::from_secs(2),
    );
    assert_eq!(result.status, "empty");
    assert!(result.error.is_none());
}

#[test]
fn opting_out_does_not_attempt_to_start_journalctl() {
    let result = collect(true, 50);
    assert_eq!(result.status, "disabled");
    assert_eq!(result.lines_requested, 50);
    assert!(result.program.is_none());
}

#[cfg(not(target_os = "linux"))]
#[test]
fn a_host_without_systemd_does_not_attempt_to_start_journalctl() {
    let result = collect(false, 200);
    assert_eq!(result.status, "not_supported");
    assert!(result.program.is_none());
}
