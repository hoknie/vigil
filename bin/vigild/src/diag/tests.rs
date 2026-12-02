use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use vigil_model::Request;

use super::Options;
use super::probe::exchange;
use super::report::save;
use super::run::collect;
use crate::socket::{self, Shared, fixture};

fn path() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "vd-{}-{}.sock",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

struct Server {
    path: PathBuf,
    stop: mpsc::Sender<()>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        let joined = self.thread.take().unwrap().join();
        if !thread::panicking() {
            joined.unwrap();
        }
        let _ = fs::remove_file(&self.path);
    }
}

fn server(mut session: impl FnMut(UnixStream) + Send + 'static) -> Server {
    let path = path();
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let (stop, stopped) = mpsc::channel();
    let thread = thread::spawn(move || {
        while stopped.try_recv().is_err() {
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    session(stream);
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(1))
                }
                Err(error) => panic!("{error}"),
            }
        }
    });
    Server {
        path,
        stop,
        thread: Some(thread),
    }
}

fn request(stream: &UnixStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    let mut input = String::new();
    BufReader::new(stream).read_line(&mut input).unwrap();
}

#[test]
fn a_diagnostic_round_reads_each_snapshot_and_the_same_batches_as_the_console_without_exposing_data()
 {
    let mut state = fixture::state();
    state.record_findings(&[fixture::finding("diag-private-sentinel")]);
    state.record_reading(fixture::reading(fixture::snapshot()));
    let shared = Shared::new(state);
    let server = server(move |mut stream| {
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        socket::serve(&mut reader, &mut stream, &shared, &|| {
            "2026-12-02T12:00:00.000Z".into()
        })
        .unwrap();
    });
    let report = collect(&Options {
        config: Some("/nonexistent/vigil-diag.yaml".into()),
        socket: Some(server.path.display().to_string()),
        repeat: 2,
        timeout: 1,
        json: true,
        no_color: false,
        journal_lines: 200,
        no_journal: true,
        output: None,
    });
    assert!(report.passed(), "{}", report.text());
    assert_eq!(report.probes.len(), 12);
    assert!(
        report
            .probes
            .iter()
            .any(|probe| probe.case == "ui-network" && probe.replies.len() == 3)
    );
    assert_eq!(report.agent.as_ref().unwrap().collectors[0].name, "network");
    assert!(
        report
            .probes
            .iter()
            .all(|probe| probe.replies.iter().all(|reply| reply.bytes > 0))
    );
    let json = serde_json::to_string(&report).unwrap();
    assert!(!json.contains("diag-private-sentinel"));
    assert!(!report.text().contains("diag-private-sentinel"));
    if cfg!(target_os = "linux") {
        assert_eq!(
            report.environment.get("process.pid"),
            Some(&std::process::id().to_string())
        );
        assert!(report.environment.contains_key("process.Threads"));
    }
}

#[test]
fn a_missing_socket_is_a_connect_failure_and_does_not_attempt_other_queries() {
    let report = collect(&Options {
        config: None,
        socket: Some(path().display().to_string()),
        repeat: 1,
        timeout: 1,
        json: false,
        no_color: false,
        journal_lines: 200,
        no_journal: true,
        output: None,
    });
    assert!(!report.passed());
    assert_eq!(report.probes.len(), 1);
    assert_eq!(report.probes[0].failure.as_ref().unwrap().stage, "connect");
}

#[test]
fn a_silent_peer_is_a_read_timeout_with_the_query_and_original_errno() {
    let (release, held) = mpsc::channel();
    let server = server(move |stream| {
        request(&stream);
        let _ = held.recv_timeout(Duration::from_secs(5));
    });
    let outcome = exchange(
        &server.path,
        1,
        "status",
        &[Request::Status],
        Duration::from_millis(30),
    );
    release.send(()).unwrap();
    let failure = outcome.probe.failure.unwrap();
    assert_eq!(failure.stage, "read");
    assert_eq!(failure.query.as_deref(), Some("status"));
    assert!(failure.timed_out);
    assert!(failure.os_error.is_some());
}

#[test]
fn a_peer_that_never_reads_a_full_request_buffer_is_a_send_timeout() {
    let (release, held) = mpsc::channel();
    let server = server(move |_stream| {
        let _ = held.recv_timeout(Duration::from_secs(5));
    });
    let requests = vec![Request::Status; 100_000];
    let outcome = exchange(
        &server.path,
        1,
        "blocked-send",
        &requests,
        Duration::from_millis(30),
    );
    release.send(()).unwrap();
    let failure = outcome.probe.failure.unwrap();
    assert_eq!(failure.stage, "send");
    assert!(failure.timed_out);
}

#[test]
fn a_partial_response_keeps_the_received_byte_count_and_names_the_read_failure() {
    let (release, held) = mpsc::channel();
    let server = server(move |mut stream| {
        request(&stream);
        stream.write_all(b"{\"reply\":").unwrap();
        let _ = held.recv_timeout(Duration::from_secs(5));
    });
    let outcome = exchange(
        &server.path,
        1,
        "status",
        &[Request::Status],
        Duration::from_millis(200),
    );
    release.send(()).unwrap();
    assert_eq!(outcome.probe.replies[0].bytes, 9);
    let failure = outcome.probe.failure.unwrap();
    assert_eq!(failure.stage, "read");
    assert!(failure.timed_out);
}

#[test]
fn invalid_json_is_a_decode_failure_without_copying_the_response_into_the_report() {
    let server = server(|mut stream| {
        request(&stream);
        stream.write_all(b"diag-private-sentinel\n").unwrap();
    });
    let outcome = exchange(
        &server.path,
        1,
        "status",
        &[Request::Status],
        Duration::from_secs(1),
    );
    assert_eq!(outcome.probe.failure.as_ref().unwrap().stage, "decode");
    assert!(
        !serde_json::to_string(&outcome.probe)
            .unwrap()
            .contains("diag-private-sentinel")
    );
}

#[test]
fn a_valid_response_to_the_wrong_query_is_a_protocol_failure() {
    let server = server(|mut stream| {
        request(&stream);
        stream
            .write_all(b"{\"reply\":\"findings\",\"findings\":[],\"dropped\":0,\"capacity\":10}\n")
            .unwrap();
    });
    let outcome = exchange(
        &server.path,
        1,
        "status",
        &[Request::Status],
        Duration::from_secs(1),
    );
    assert_eq!(outcome.probe.failure.unwrap().stage, "protocol");
}

#[test]
fn a_batch_timeout_names_the_second_query_and_keeps_the_first_successful_reply() {
    let (release, held) = mpsc::channel();
    let status = socket::answer(
        &Request::Status,
        &fixture::state(),
        "2026-12-02T12:00:00.000Z".into(),
    )
    .to_line();
    let server = server(move |mut stream| {
        request(&stream);
        stream.write_all(status.as_bytes()).unwrap();
        let _ = held.recv_timeout(Duration::from_secs(5));
    });
    let outcome = exchange(
        &server.path,
        1,
        "ui-home",
        &[Request::Status, Request::Findings { limit: None }],
        Duration::from_millis(200),
    );
    release.send(()).unwrap();
    assert_eq!(outcome.probe.replies.len(), 2);
    assert!(outcome.probe.replies[0].bytes > 0);
    assert_eq!(outcome.probe.replies[1].bytes, 0);
    let failure = outcome.probe.failure.unwrap();
    assert_eq!(failure.query.as_deref(), Some("findings"));
    assert!(failure.timed_out);
}

#[test]
fn a_later_success_does_not_erase_an_intermittent_failure() {
    let shared = Shared::new(fixture::state());
    let mut first = true;
    let server = server(move |mut stream| {
        if first {
            first = false;
            request(&stream);
            stream.write_all(b"invalid\n").unwrap();
            return;
        }
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        socket::serve(&mut reader, &mut stream, &shared, &|| {
            "2026-12-02T12:00:00.000Z".into()
        })
        .unwrap();
    });
    let report = collect(&Options {
        config: None,
        socket: Some(server.path.display().to_string()),
        repeat: 2,
        timeout: 1,
        json: true,
        no_color: false,
        journal_lines: 200,
        no_journal: true,
        output: None,
    });
    assert!(!report.passed());
    assert!(report.probes[0].failure.is_some());
    assert!(
        report
            .probes
            .iter()
            .any(|probe| probe.round == 2 && probe.case == "ui-home" && probe.failure.is_none())
    );
}

#[test]
fn a_peer_closing_without_a_newline_is_not_a_successful_response() {
    let server = server(|mut stream| {
        request(&stream);
        stream.write_all(b"{\"reply\":\"status\"}").unwrap();
    });
    let outcome = exchange(
        &server.path,
        1,
        "status",
        &[Request::Status],
        Duration::from_secs(1),
    );
    let failure = outcome.probe.failure.unwrap();
    assert_eq!(failure.stage, "read");
    assert_eq!(failure.kind, "UnexpectedEof");
}

#[test]
fn a_saved_report_is_private_and_an_existing_file_is_never_replaced() {
    let path = path();
    save(Some(&path), b"first").unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(save(Some(&path), b"second").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"first");
    fs::remove_file(path).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_accept_queue_times_out_in_connect_instead_of_hanging_the_diagnostic_command() {
    use std::os::fd::AsRawFd;
    let path = path();
    let listener = UnixListener::bind(&path).unwrap();
    assert_eq!(unsafe { libc::listen(listener.as_raw_fd(), 0) }, 0);
    let _first = super::connect::connect(&path, Duration::from_secs(1)).unwrap();
    let outcome = exchange(
        &path,
        1,
        "status",
        &[Request::Status],
        Duration::from_millis(30),
    );
    let failure = outcome.probe.failure.unwrap();
    assert_eq!(failure.stage, "connect");
    assert!(failure.timed_out);
    fs::remove_file(path).unwrap();
}
