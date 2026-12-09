//! Native HTTP client for the loopback simulation clock.
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const USAGE: &str = "Usage:\n  simumonde-clock-client status <loopback-port>\n  simumonde-clock-client advance <loopback-port> <receipt-key> <elapsed-ms>\n  simumonde-clock-client pause <loopback-port> <receipt-key> <elapsed-ms>\n\nOnly connects to 127.0.0.1. Applied/replayed results are identical HTTP 200 JSON; a conflicting receipt returns HTTP 409 and a nonzero exit.";
const RESPONSE_LIMIT: usize = 8192;
const TIMEOUT: Duration = Duration::from_secs(3);

fn main() -> ExitCode {
    let args: Result<Vec<_>, _> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect();
    let result = args
        .map_err(|_| USAGE.to_owned())
        .and_then(|args| run(&args));
    match result {
        Ok(body) => match writeln!(io::stdout().lock(), "{body}") {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                let _ = writeln!(io::stderr().lock(), "cannot output reply: {error}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            let _ = writeln!(io::stderr().lock(), "{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<String, String> {
    let (port, command) = match args {
        [help] if help == "-h" || help == "--help" => return Ok(USAGE.to_owned()),
        [action, port] if action == "status" => (port, None),
        [action, port, key, elapsed] if matches!(action.as_str(), "advance" | "pause") => {
            if !(16..=128).contains(&key.len())
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return Err("invalid receipt key".to_owned());
            }
            let elapsed = elapsed
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && *value >= 0.0)
                .ok_or("elapsed-ms must be a finite nonnegative number")?;
            // Canonicalize through f64 so overlong textual aliases of the
            // same duration do not exceed the server's command body bound.
            (port, Some((action, format!("{key} {elapsed:e}"))))
        }
        _ => return Err(USAGE.to_owned()),
    };
    let port = port
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| port.parse::<u16>().ok())
        .flatten()
        .filter(|n| *n != 0)
        .ok_or("loopback port must be a number in 1..=65535")?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, TIMEOUT)
        .map_err(|e| format!("cannot connect to {address}: {e}"))?;
    stream
        .set_write_timeout(Some(TIMEOUT))
        .map_err(|e| e.to_string())?;
    if let Some((action, body)) = command {
        write!(stream, "POST /{action} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/vnd.simumonde.clock-command\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    } else {
        write!(stream, "GET /status HTTP/1.1\r\nHost: {address}\r\n\r\n")
    }.map_err(|e| format!("cannot write HTTP request: {e}"))?;

    let mut response = Vec::new();
    let deadline = Instant::now() + TIMEOUT;
    let mut chunk = [0; 1024];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("HTTP response timed out".to_owned());
        }
        stream
            .set_read_timeout(Some(remaining))
            .map_err(|e| e.to_string())?;
        let n = stream
            .read(&mut chunk)
            .map_err(|e| format!("cannot read HTTP response: {e}"))?;
        if n == 0 {
            break;
        }
        if response.len() + n > RESPONSE_LIMIT {
            return Err("HTTP response too large".to_owned());
        }
        response.extend_from_slice(&chunk[..n]);
    }
    decode_reply(&response)
}

fn decode_reply(response: &[u8]) -> Result<String, String> {
    let invalid = "invalid clock HTTP response";
    let response = std::str::from_utf8(response).map_err(|_| invalid)?;
    let (headers, body) = response.split_once("\r\n\r\n").ok_or(invalid)?;
    let mut headers = headers.split("\r\n");
    let status_line = headers.next().ok_or(invalid)?;
    let mut status = status_line.splitn(3, ' ');
    let (Some("HTTP/1.1"), Some(status), Some(_)) = (status.next(), status.next(), status.next())
    else {
        return Err(invalid.to_owned());
    };
    let status = status
        .parse::<u16>()
        .ok()
        .filter(|n| (100..=599).contains(n))
        .ok_or(invalid)?;
    let mut length = None;
    let mut json = false;
    for header in headers {
        let (key, value) = header.split_once(':').ok_or(invalid)?;
        match key.to_ascii_lowercase().as_str() {
            "content-length" if length.is_none() => {
                length = Some(value.trim_ascii().parse::<usize>().map_err(|_| invalid)?);
            }
            "content-type" if !json && value.trim_ascii() == "application/json" => json = true,
            "content-type" | "content-length" | "transfer-encoding" => {
                return Err(invalid.to_owned());
            }
            _ => {}
        }
    }
    if !json || length != Some(body.len()) {
        return Err(invalid.to_owned());
    }
    match status {
        200 if body.starts_with('{')
            && body.ends_with('}')
            && body.bytes().all(|b| (0x20..=0x7e).contains(&b)) =>
        {
            Ok(body.to_owned())
        }
        200 => Err(invalid.to_owned()),
        409 if body == r#"{"error":"clock_reviewed_publication_changed"}"# => Err(
            "HTTP 409: reviewed clock publication changed; inspect it before restarting; request not retried".to_owned(),
        ),
        409 => Err("HTTP 409: receipt key conflicts with an earlier command".to_owned()),
        423 if body == r#"{"error":"clock_writer_busy"}"# => Err(
            "HTTP 423: clock writer busy; no command applied; request not retried".to_owned(),
        ),
        500 if body == r#"{"error":"clock_restart_required"}"# => Err(
            "HTTP 500: clock stopped after a storage failure; inspect the published checkpoint before restarting; request not retried".to_owned(),
        ),
        _ => Err(format!("HTTP {status}: clock request failed")),
    }
}

#[cfg(test)]
mod tests {
    use super::decode_reply;

    #[test]
    fn exact_busy_is_distinct_from_failed_storage_or_receipt_conflict() {
        let reply = |body: &str| {
            format!(
                "HTTP/1.1 423 Locked\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len(),
            )
        };
        let known = reply(r#"{"error":"clock_writer_busy"}"#);
        assert!(
            decode_reply(known.as_bytes())
                .unwrap_err()
                .contains("no command applied")
        );
        let unknown = reply(r#"{"error":"elsewhere"}"#);
        assert_eq!(
            decode_reply(unknown.as_bytes()).unwrap_err(),
            "HTTP 423: clock request failed"
        );
    }

    #[test]
    fn exact_restart_required_is_a_terminal_operator_error() {
        let response = |body: &str| {
            format!(
                "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
        };
        let exact = response(r#"{"error":"clock_restart_required"}"#);
        assert!(
            decode_reply(exact.as_bytes())
                .unwrap_err()
                .ends_with("request not retried")
        );
        let unknown = response(r#"{"error":"clock operation failed"}"#);
        assert_eq!(
            decode_reply(unknown.as_bytes()).unwrap_err(),
            "HTTP 500: clock request failed"
        );
    }
}
