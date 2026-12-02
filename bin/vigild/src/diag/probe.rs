use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use vigil_model::{AgentStatus, Request, Response};

use super::connect::{connect, peer_pid, remaining, wait};
use super::report::{Failure, Probe, Reply};

const MAX_RESPONSE: usize = 64 * 1024 * 1024;

pub struct Outcome {
    pub probe: Probe,
    pub agent: Option<AgentStatus>,
}

pub fn milliseconds(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

pub fn exchange(
    path: &Path,
    round: u16,
    case: &str,
    requests: &[Request],
    timeout: Duration,
) -> Outcome {
    let started = Instant::now();
    let mut outcome = Outcome {
        probe: Probe {
            round,
            case: case.into(),
            connect_ms: 0.0,
            send_ms: 0.0,
            total_ms: 0.0,
            peer_pid: None,
            replies: Vec::new(),
            failure: None,
        },
        agent: None,
    };
    if let Err(failure) = talk(path, requests, timeout, &mut outcome) {
        outcome.probe.failure = Some(failure);
    }
    outcome.probe.total_ms = milliseconds(started);
    outcome
}

fn talk(
    path: &Path,
    requests: &[Request],
    timeout: Duration,
    outcome: &mut Outcome,
) -> Result<(), Failure> {
    let started = Instant::now();
    let connected = connect(path, timeout);
    outcome.probe.connect_ms = milliseconds(started);
    let mut stream = connected.map_err(|error| failure("connect", None, error))?;
    outcome.probe.peer_pid = peer_pid(&stream);
    let payload: String = requests.iter().map(Request::to_line).collect();
    let started = Instant::now();
    let sent = send(&mut stream, payload.as_bytes(), Instant::now() + timeout);
    outcome.probe.send_ms = milliseconds(started);
    sent.map_err(|error| failure("send", None, error))?;
    let mut reader = BufReader::new(stream);
    for request in requests {
        let query = name(request);
        let started = Instant::now();
        let mut reply = Reply {
            query: query.clone(),
            bytes: 0,
            read_ms: 0.0,
            decode_ms: 0.0,
        };
        let line = line(&mut reader, Instant::now() + timeout, &mut reply.bytes);
        reply.read_ms = milliseconds(started);
        let started = Instant::now();
        let decoded = line.map_err(|error| failure("read", Some(query.clone()), error))
            .and_then(|bytes| {
                serde_json::from_slice::<Response>(&bytes).map_err(|_| protocol("decode", &query, "response is not a valid Vigil protocol response"))
            })
            .and_then(|response| {
                if let Response::Error { error } = &response {
                    return Err(protocol("protocol", &query, &format!("agent refused the query ({})", error.code)));
                }
                if !matches!((request, &response),
                    (Request::Status, Response::Status { .. }) |
                    (Request::Findings { .. }, Response::Findings { .. })) &&
                    !matches!((request, &response), (Request::Snapshot { collector: wanted }, Response::Snapshot { collector, .. }) if wanted == collector) {
                    return Err(protocol("protocol", &query, "response does not match the query"));
                }
                Ok(response)
            });
        reply.decode_ms = milliseconds(started);
        outcome.probe.replies.push(reply);
        if let Response::Status { agent, .. } = decoded? {
            outcome.agent = Some(*agent);
        }
    }
    Ok(())
}

fn send(
    stream: &mut std::os::unix::net::UnixStream,
    mut bytes: &[u8],
    deadline: Instant,
) -> io::Result<()> {
    while !bytes.is_empty() {
        remaining(deadline)?;
        match stream.write(bytes) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "socket accepted no request bytes",
                ));
            }
            Ok(written) => bytes = &bytes[written..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                wait(stream, libc::POLLOUT, deadline).map_err(|waiting| {
                    if waiting.kind() == io::ErrorKind::TimedOut {
                        error
                    } else {
                        waiting
                    }
                })?;
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn line(
    reader: &mut BufReader<std::os::unix::net::UnixStream>,
    deadline: Instant,
    bytes: &mut usize,
) -> io::Result<Vec<u8>> {
    let mut result = Vec::new();
    loop {
        remaining(deadline)?;
        let buffer = match reader.fill_buf() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                wait(reader.get_ref(), libc::POLLIN, deadline).map_err(|waiting| {
                    if waiting.kind() == io::ErrorKind::TimedOut {
                        error
                    } else {
                        waiting
                    }
                })?;
                continue;
            }
            other => other?,
        };
        if buffer.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "connection closed before a complete response",
            ));
        }
        let end = buffer
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|at| at + 1);
        let length = end.unwrap_or(buffer.len());
        if result.len() + length > MAX_RESPONSE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "response exceeds 64 MiB",
            ));
        }
        result.extend_from_slice(&buffer[..length]);
        *bytes += length;
        reader.consume(length);
        if end.is_some() {
            return Ok(result);
        }
    }
}

pub fn name(request: &Request) -> String {
    match request {
        Request::Status => "status".into(),
        Request::Findings { limit: Some(limit) } => format!("findings limit={limit}"),
        Request::Findings { limit: None } => "findings".into(),
        Request::Snapshot { collector } => format!("snapshot {collector}"),
        _ => "unsupported query".into(),
    }
}

fn failure(stage: &str, query: Option<String>, error: io::Error) -> Failure {
    Failure {
        stage: stage.into(),
        query,
        kind: format!("{:?}", error.kind()),
        os_error: error.raw_os_error(),
        timed_out: matches!(
            error.kind(),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
        ),
        message: error.to_string(),
    }
}

fn protocol(stage: &str, query: &str, message: &str) -> Failure {
    Failure {
        stage: stage.into(),
        query: Some(query.into()),
        kind: "Protocol".into(),
        os_error: None,
        timed_out: false,
        message: message.into(),
    }
}
