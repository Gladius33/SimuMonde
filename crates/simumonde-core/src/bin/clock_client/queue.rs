use std::collections::BTreeSet;
use std::io::Read;

const MAX_BYTES: usize = 8192;
const MAX_ROWS: usize = 16;

#[derive(Debug)]
pub struct Row {
    pub action: String,
    pub body: String,
}

pub fn command(key: &str, elapsed: &str) -> Result<String, &'static str> {
    if !(16..=128).contains(&key.len())
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err("invalid receipt key");
    }
    let elapsed = elapsed
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .ok_or("elapsed-ms must be a finite nonnegative number")?;
    Ok(format!("{key} {elapsed:e}"))
}

pub fn read(input: impl Read) -> Result<Vec<Row>, String> {
    let mut bytes = Vec::new();
    input
        .take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read queued clock commands".to_owned())?;
    if bytes.len() > MAX_BYTES {
        return Err("clock queue exceeds byte limit".to_owned());
    }
    let body = std::str::from_utf8(&bytes)
        .ok()
        .filter(|s| s.is_ascii())
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or("expected an ASCII clock queue with LF endings")?;
    let mut keys = BTreeSet::new();
    let mut queue = Vec::new();
    for (index, line) in body.split('\n').enumerate() {
        let fields: Vec<_> = line.split(' ').collect();
        let [action @ ("advance" | "pause"), key, elapsed] = fields.as_slice() else {
            return Err(format!("invalid clock queue row {}", index + 1));
        };
        if queue.len() == MAX_ROWS {
            return Err("clock queue exceeds row limit".to_owned());
        }
        let body =
            command(key, elapsed).map_err(|msg| format!("clock queue row {}: {msg}", index + 1))?;
        if !keys.insert(*key) {
            return Err(format!(
                "repeated receipt key on clock queue row {}",
                index + 1
            ));
        }
        queue.push(Row {
            action: (*action).to_owned(),
            body,
        });
    }
    Ok(queue)
}

#[test]
fn clock_queue_requires_a_complete_bounded_plan_before_any_transport() {
    let input = b"advance valid-receipt-01 100\npause valid-receipt-02 5e1\n";
    let p = read(input.as_slice()).unwrap();
    assert_eq!(p.len(), 2);
    assert_eq!(
        (&*p[0].action, &*p[0].body),
        ("advance", "valid-receipt-01 1e2")
    );
    assert_eq!(
        (&*p[1].action, &*p[1].body),
        ("pause", "valid-receipt-02 5e1")
    );
    for b in [
        &b""[..],
        &input[..input.len() - 1],
        b"pause valid-receipt-01 NaN\n",
        b"pause valid-receipt-01 0\nadvance valid-receipt-01 5\n",
        b"pause valid-receipt-01 0\r\n",
        b"save valid-receipt-01 1\n",
    ] {
        assert!(read(b).is_err());
    }
}

fn exact_counter(raw: &str) -> Option<u64> {
    let n: u64 = raw.parse().ok()?;
    (n.to_string() == raw).then_some(n)
}

pub fn receipt_route(rows: &[Row], index: &str) -> Result<String, String> {
    let i = exact_counter(index)
        .and_then(|n| usize::try_from(n).ok())
        .and_then(|n| n.checked_sub(1))
        .and_then(|n| rows.get(n))
        .ok_or("choose a row number in the validated clock queue")?;
    let (key, elapsed) = i.body.split_once(' ').ok_or("invalid queued receipt")?;
    Ok(format!("/receipt/{}/{key}/{elapsed}", i.action))
}

pub fn validate_receipt(reply: String) -> Result<String, String> {
    let matched = reply
        .strip_prefix(r#"{"scope":"clock-receipt-v2","outcome":"matched","ticks":"#)
        .and_then(|s| s.strip_suffix('}'))
        .and_then(exact_counter)
        .is_some_and(|x| u32::try_from(x).is_ok());
    if matched
        || matches!(
            reply.as_str(),
            r#"{"scope":"clock-receipt-v2","outcome":"conflict"}"#
                | r#"{"scope":"clock-receipt-v2","outcome":"unknown-or-evicted"}"#
        )
    {
        Ok(reply)
    } else {
        Err("unrecognized clock receipt observation; no command sent".to_owned())
    }
}

#[test]
fn clock_queue_receipt_rejects_noncanonical_rows_and_malformed_observations() {
    let plan = read(&b"advance valid-receipt-01 100\npause valid-receipt-02 5e1\n"[..]).unwrap();
    assert_eq!(
        receipt_route(&plan, "2").unwrap(),
        "/receipt/pause/valid-receipt-02/5e1"
    );
    assert!(
        ["0", "03", "+1", "3"]
            .iter()
            .all(|i| receipt_route(&plan, i).is_err())
    );
    for body in [
        r#"{"ticks":2}"#,
        r#"{"scope":"clock-receipt-v2","outcome":"matched","ticks":4294967296}"#,
        r#"{"scope":"clock-receipt-v2","outcome":"missing"}"#,
    ] {
        assert!(validate_receipt(body.to_owned()).is_err());
    }
}

fn exact_status(raw: &str) -> bool {
    let Some(body) = raw.strip_prefix('{').and_then(|b| b.strip_suffix('}')) else {
        return false;
    };
    let entries: Vec<_> = body.split(',').collect();
    let expected = [
        "ticks",
        "last_batch",
        "debt_ms",
        "dropped_ms",
        "gap_events",
        "catch_up_events",
    ];
    entries.len() == expected.len()
        && entries
            .iter()
            .zip(expected)
            .enumerate()
            .all(|(i, (entry, name))| {
                let json_prefix = format!("\"{name}\":");
                entry.strip_prefix(&json_prefix).is_some_and(|s| {
                    if matches!(i, 2 | 3) {
                        s.parse::<f64>()
                            .is_ok_and(|v| v.is_finite() && v >= 0.0 && v.to_string() == s)
                    } else {
                        exact_counter(s).is_some()
                    }
                })
            })
}

/// The input is never written. If the read-only preflight fails, this
/// function submits no commands; after any uncertain result it stops.
pub fn submit(
    rows: &[Row],
    mut send: impl FnMut(Option<&Row>) -> Result<String, String>,
) -> Result<String, String> {
    let status = send(None)
        .map_err(|why| format!("clock queue preflight failed; no queued command sent: {why}"))?;
    if !exact_status(&status) {
        return Err("unrecognized clock status; no queued command sent".to_owned());
    }
    let mut output = format!("simumonde-clock-queue-v1 acknowledged {}", rows.len());
    for (i, row) in rows.iter().enumerate() {
        let result = send(Some(row)).and_then(|reply| {
            reply.strip_prefix("{\"ticks\":").and_then(|s| s.strip_suffix('}'))
                .and_then(exact_counter).ok_or("invalid command acknowledgement".to_owned())
        }).map_err(|why| format!(
            "clock queue stopped at row {} after {i} acknowledgements; outcome of that row not confirmed, no later row sent: {why}", i+1
        ))?;
        use std::fmt::Write as _;
        writeln!(output).unwrap();
        write!(output, "row {} ticks {result}", i + 1).unwrap();
    }
    Ok(output)
}

#[test]
fn clock_queue_submits_no_post_on_failed_preflight_and_stops_after_an_unknown_acknowledgement() {
    use std::cell::Cell;
    let valid = r#"{"ticks":0,"last_batch":0,"debt_ms":0,"dropped_ms":0,"gap_events":0,"catch_up_events":0}"#;
    let wrong = r#"{"ticks":0,"last_batch":0,"debt_ms":NaN,"dropped_ms":0,"gap_events":0,"catch_up_events":0}"#;
    let plan = read(&b"advance valid-receipt-01 100\npause valid-receipt-02 5e1\n"[..]).unwrap();
    for body in [Err("not reachable"), Ok("{}"), Ok(wrong)] {
        let result = submit(&plan, |row| {
            assert!(row.is_none());
            body.map(str::to_owned).map_err(str::to_owned)
        });
        assert!(result.unwrap_err().contains("no queued command sent"));
    }
    let calls = Cell::new(0);
    let result = submit(&plan, |row| {
        let count = calls.get();
        calls.set(count + 1);
        match count {
            0 => {
                assert!(row.is_none());
                Ok(valid.to_owned())
            }
            1 => {
                assert!(row.is_some());
                Ok(r#"{"ticks":2}"#.to_owned())
            }
            2 => {
                assert!(row.is_some());
                Err("response lost".to_owned())
            }
            _ => panic!("unexpected retry"),
        }
    });
    let why = result.unwrap_err();
    assert!(why.contains("row 2 after 1 acknowledgements"), "{why}");
    assert_eq!(calls.get(), 3);
}
