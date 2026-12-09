//! Single-writer local HTTP/1.1 bridge. No external interface, auth, CORS,
//! concurrency, TLS, or compatibility claim for the historical World API.
use simumonde_core::command_checkpoint::{CheckpointError, CheckpointWriter};
use simumonde_core::command_receipts::{CommandReceipts, ReceiptError};
use simumonde_core::command_transaction::{CommandError, CommandOutcome};
use simumonde_core::scheduler::SchedulerSnapshot;
use simumonde_core::scheduler_checkpoint::{
    ClockReceiptCheck, PersistentClock, ReviewedPersistentClock,
};
use std::collections::BTreeMap;
use std::io::{self, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const HEADER_LIMIT: usize = 4096;
const BODY_LIMIT: usize = 256;
const COMMAND_TYPE: &str = "application/vnd.simumonde.clock-command";
const TIMEOUT: Duration = Duration::from_secs(2);

fn main() -> ExitCode {
    if let Err(error) = run() {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (path, port, reviewed) = match args.as_slice() {
        [path, port] => (path, port, None),
        [path, port, flag, reviewed] if flag == "--expect-publication" => {
            (path, port, Some(Path::new(reviewed)))
        }
        _ => return Err(
            "Usage: simumonde-clock-http <checkpoint> <loopback-port> [--expect-publication <reviewed-v2-copy>]; use 0 for an ephemeral port".to_owned()
        ),
    };
    let port = port
        .to_str()
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or("invalid port")?;
    let path = Path::new(path);
    let mut reviewed = if let Some(expected) = reviewed {
        Some(
            ReviewedPersistentClock::open(path, expected)
                .map_err(|e| format!("cannot open reviewed clock: {e:?}"))?,
        )
    } else {
        PersistentClock::open(path).map_err(|e| format!("cannot open clock: {e:?}"))?;
        None
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|e| format!("cannot bind loopback: {e}"))?;
    let address = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .to_string();
    writeln!(io::stdout().lock(), "{address}").map_err(|e| e.to_string())?;
    for stream in listener.incoming() {
        let mut stream = stream.map_err(|e| format!("cannot accept connection: {e}"))?;
        if stream.set_write_timeout(Some(TIMEOUT)).is_ok() {
            let response = serve(&mut stream, &address, path, reviewed.as_mut());
            let stop = match &response {
                Err(Problem::PersistenceUncertain) => {
                    Some("clock storage failed; inspect the published checkpoint before restarting")
                }
                Err(Problem::ReviewedPublicationChanged) => {
                    Some("reviewed clock publication changed; inspect it before restarting")
                }
                _ => None,
            };
            // A disconnected client must not keep this writer alive after
            // an unverified persistence outcome.
            let _ = write_response(&mut stream, response);
            if let Some(reason) = stop {
                return Err(reason.to_owned());
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Problem {
    BadRequest,
    NotFound,
    Conflict,
    WriterBusy,
    ReviewedPublicationChanged,
    ServerError,
    PersistenceUncertain,
}

fn serve(
    stream: &mut TcpStream,
    address: &str,
    path: &Path,
    reviewed: Option<&mut ReviewedPersistentClock>,
) -> Result<String, Problem> {
    let mut io = BufReader::new(DeadlineRead {
        stream,
        expires: Instant::now() + TIMEOUT,
    });
    // Limit framing before decoding. Only one request per connection.
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        if header.len() == HEADER_LIMIT {
            return Err(Problem::BadRequest);
        }
        let mut byte = [0];
        io.read_exact(&mut byte).map_err(|_| Problem::BadRequest)?;
        header.push(byte[0]);
    }
    let text = std::str::from_utf8(&header[..header.len() - 4]).map_err(|_| Problem::BadRequest)?;
    let mut lines = text.split("\r\n");
    let request = lines.next().ok_or(Problem::BadRequest)?;
    let mut parts = request.split(' ');
    let (Some(method), Some(route), Some("HTTP/1.1"), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Problem::BadRequest);
    };

    let mut headers = BTreeMap::new();
    for line in lines {
        let (key, value) = line.split_once(':').ok_or(Problem::BadRequest)?;
        if key.is_empty()
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || !value
                .bytes()
                .all(|b| b == b'\t' || (0x20..=0x7e).contains(&b))
        {
            return Err(Problem::BadRequest);
        }
        if headers
            .insert(key.to_ascii_lowercase(), value.trim_ascii())
            .is_some()
        {
            return Err(Problem::BadRequest);
        }
    }
    if headers.get("host") != Some(&address)
        || ["transfer-encoding", "expect", "origin", "upgrade"]
            .iter()
            .any(|key| headers.contains_key(*key))
    {
        return Err(Problem::BadRequest);
    }
    let length = headers
        .get("content-length")
        .map(|value| {
            if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Err(Problem::BadRequest);
            }
            value.parse::<usize>().map_err(|_| Problem::BadRequest)
        })
        .transpose()?;
    match (method, route) {
        ("GET", "/status") if length.unwrap_or_default() == 0 => {
            if let Some(owner) = reviewed {
                owner
                    .status()
                    .map(format_status)
                    .map_err(|_| Problem::PersistenceUncertain)
            } else {
                status(path)
            }
        }
        ("GET", "/status") => Err(Problem::BadRequest),
        ("GET", route) if route.starts_with("/receipt/") => {
            if length.unwrap_or_default() != 0 {
                return Err(Problem::BadRequest);
            }
            let mut fields = route.split('/');
            let (
                Some(""),
                Some("receipt"),
                Some(mode @ ("advance" | "pause")),
                Some(key),
                Some(elapsed),
                None,
            ) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            )
            else {
                return Err(Problem::BadRequest);
            };
            let elapsed = validate_command_fields(key, elapsed)?;
            let result = if let Some(owner) = reviewed {
                owner
                    .check_receipt(key, elapsed, mode == "pause")
                    .map_err(|_| Problem::PersistenceUncertain)
            } else {
                PersistentClock::check_receipt(path, key, elapsed, mode == "pause")
                    .map_err(|_| Problem::ServerError)
            }?;
            Ok(match result {
                ClockReceiptCheck::Matched { ticks } => {
                    format!(r#"{{"scope":"clock-receipt-v2","outcome":"matched","ticks":{ticks}}}"#)
                }
                ClockReceiptCheck::Conflict => {
                    r#"{"scope":"clock-receipt-v2","outcome":"conflict"}"#.to_owned()
                }
                ClockReceiptCheck::UnknownOrEvicted => {
                    r#"{"scope":"clock-receipt-v2","outcome":"unknown-or-evicted"}"#.to_owned()
                }
            })
        }

        ("POST", "/advance" | "/pause") => {
            if headers.get("content-type") != Some(&COMMAND_TYPE) {
                return Err(Problem::BadRequest);
            }
            let length = length
                .filter(|n| (1..=BODY_LIMIT).contains(n))
                .ok_or(Problem::BadRequest)?;
            let mut body = [0; BODY_LIMIT];
            io.read_exact(&mut body[..length])
                .map_err(|_| Problem::BadRequest)?;
            clock_command(path, route == "/pause", &body[..length], reviewed)
        }
        _ => Err(Problem::NotFound),
    }
}

struct DeadlineRead<'a> {
    stream: &'a mut TcpStream,
    expires: Instant,
}

impl Read for DeadlineRead<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let remaining = self.expires.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        self.stream.set_read_timeout(Some(remaining))?;
        self.stream.read(buf)
    }
}

fn status(path: &Path) -> Result<String, Problem> {
    // Read one published native image only; never serve an old retained
    // in-memory copy after a different owner committed a command.
    let status = PersistentClock::open(path)
        .and_then(|clock| clock.status())
        .map_err(|_| Problem::ServerError)?;
    Ok(format_status(status))
}

fn format_status(status: SchedulerSnapshot) -> String {
    let c = status.counters;
    format!(
        concat!(
            r#"{{"ticks":{},"last_batch":{},"debt_ms":{},"dropped_ms":{},"#,
            r#""gap_events":{},"catch_up_events":{}}}"#
        ),
        c.ticks, c.last_batch, c.debt_ms, c.dropped_ms, c.gap_events, c.catch_up_events,
    )
}

fn validate_command_fields(key: &str, elapsed: &str) -> Result<f64, Problem> {
    let elapsed = elapsed
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or(Problem::BadRequest)?;
    // Refuse malformed requests without acquiring an owner or touching
    // storage. The existing receipt parser owns the exact key syntax.
    CommandReceipts::<()>::default()
        .lookup(key, [0; 32])
        .map_err(|_| Problem::BadRequest)?;
    Ok(elapsed)
}

fn clock_command(
    path: &Path,
    paused: bool,
    body: &[u8],
    reviewed: Option<&mut ReviewedPersistentClock>,
) -> Result<String, Problem> {
    let body = std::str::from_utf8(body).map_err(|_| Problem::BadRequest)?;
    let mut fields = body.split_ascii_whitespace();
    let (Some(key), Some(elapsed), None) = (fields.next(), fields.next(), fields.next()) else {
        return Err(Problem::BadRequest);
    };
    let elapsed = validate_command_fields(key, elapsed)?;
    let result = if let Some(owner) = reviewed {
        owner.submit(key, elapsed, paused)
    } else {
        let writer = match CheckpointWriter::acquire(path) {
            Ok(writer) => writer,
            Err(CheckpointError::WriterBusy) => return Err(Problem::WriterBusy),
            Err(_) => return Err(Problem::PersistenceUncertain),
        };
        let mut clock =
            PersistentClock::open(writer.path()).map_err(|_| Problem::PersistenceUncertain)?;
        let result = if paused {
            clock.advance_paused(key, elapsed)
        } else {
            clock.advance(key, elapsed)
        };
        drop(writer);
        result
    };
    let ticks = match result {
        Ok(CommandOutcome::Applied(ticks) | CommandOutcome::Replayed(ticks)) => ticks,
        Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => {
            return Err(Problem::Conflict);
        }
        Err(CommandError::Receipt(ReceiptError::InvalidKey)) => return Err(Problem::BadRequest),
        Err(CommandError::Persist(CheckpointError::WriterBusy)) => return Err(Problem::WriterBusy),
        Err(CommandError::Persist(CheckpointError::StalePublication)) => {
            return Err(Problem::ReviewedPublicationChanged);
        }
        Err(CommandError::Persist(_)) => return Err(Problem::PersistenceUncertain),
        Err(_) => return Err(Problem::ServerError),
    };
    Ok(format!(r#"{{"ticks":{ticks}}}"#))
}

fn write_response(stream: &mut TcpStream, response: Result<String, Problem>) -> io::Result<()> {
    let (status, error) = match &response {
        Ok(_) => ("200 OK", ""),
        Err(Problem::BadRequest) => ("400 Bad Request", r#"{"error":"invalid request"}"#),
        Err(Problem::NotFound) => ("404 Not Found", r#"{"error":"not found"}"#),
        Err(Problem::Conflict) => ("409 Conflict", r#"{"error":"receipt conflict"}"#),
        Err(Problem::ReviewedPublicationChanged) => (
            "409 Conflict",
            r#"{"error":"clock_reviewed_publication_changed"}"#,
        ),
        Err(Problem::WriterBusy) => ("423 Locked", r#"{"error":"clock_writer_busy"}"#),
        Err(Problem::PersistenceUncertain) => (
            "500 Internal Server Error",
            r#"{"error":"clock_restart_required"}"#,
        ),
        Err(Problem::ServerError) => (
            "500 Internal Server Error",
            r#"{"error":"clock operation failed"}"#,
        ),
    };
    let body = response.as_deref().unwrap_or(error);
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
