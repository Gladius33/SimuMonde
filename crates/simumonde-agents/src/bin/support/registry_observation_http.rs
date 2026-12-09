//! Optional local read-only snapshot transport. No writers, file selection,
//! request bodies, open CORS, or historical UI endpoints.
use std::io::{self, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

const BUDGET: Duration = Duration::from_secs(2);
const HEADER_LIMIT: usize = 4096;

pub(super) fn listen(port: u16, snapshot: &str) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let address = listener.local_addr()?;
    {
        let mut out = io::stdout().lock();
        writeln!(out, "{address}")?;
        out.flush()?;
    }
    for candidate in listener.incoming() {
        let mut stream = match candidate {
            Ok(stream) => stream,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let status = classify(&mut stream, address);
        if stream.set_write_timeout(Some(BUDGET)).is_ok() {
            let (line, body) = match status {
                Ok(()) => ("200 OK", snapshot),
                Err(Status::Bad) => ("400 Bad Request", "{}\n"),
                Err(Status::Missing) => ("404 Not Found", "{}\n"),
                Err(Status::Method) => ("405 Method Not Allowed\r\nAllow: GET", "{}\n"),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Status {
    Bad,
    Missing,
    Method,
}

struct Deadline<'a> {
    stream: &'a mut TcpStream,
    until: Instant,
}
impl Read for Deadline<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let remaining = self.until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        self.stream.set_read_timeout(Some(remaining))?;
        self.stream.read(out)
    }
}

fn classify(stream: &mut TcpStream, address: SocketAddr) -> Result<(), Status> {
    let mut read = BufReader::new(Deadline {
        stream,
        until: Instant::now() + BUDGET,
    });
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"\r\n\r\n") {
        if bytes.len() == HEADER_LIMIT {
            return Err(Status::Bad);
        }
        let mut byte = [0];
        read.read_exact(&mut byte).map_err(|_| Status::Bad)?;
        bytes.push(byte[0]);
    }
    let text = std::str::from_utf8(&bytes[..bytes.len() - 4]).map_err(|_| Status::Bad)?;
    if !text.is_ascii() {
        return Err(Status::Bad);
    }
    let mut lines = text.split("\r\n");
    let mut command = lines.next().ok_or(Status::Bad)?.split(' ');
    let (Some(method), Some(route), Some("HTTP/1.1"), None) = (
        command.next(),
        command.next(),
        command.next(),
        command.next(),
    ) else {
        return Err(Status::Bad);
    };
    let mut host = false;
    let mut zero = false;
    let expected = address.to_string();
    for header in lines {
        let (key, value) = header.split_once(':').ok_or(Status::Bad)?;
        if key.is_empty()
            || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || !value
                .bytes()
                .all(|c| c == b'\t' || c == b' ' || c.is_ascii_graphic())
        {
            return Err(Status::Bad);
        }
        if key.eq_ignore_ascii_case("host") {
            if host || value.trim() != expected {
                return Err(Status::Bad);
            }
            host = true;
        } else if key.eq_ignore_ascii_case("content-length") {
            if zero || value.trim() != "0" {
                return Err(Status::Bad);
            }
            zero = true;
        } else if key.eq_ignore_ascii_case("transfer-encoding") {
            return Err(Status::Bad);
        }
    }
    if !host {
        return Err(Status::Bad);
    }
    if method != "GET" {
        return Err(Status::Method);
    }
    if route != "/api/v1/places" {
        return Err(Status::Missing);
    }
    Ok(())
}
