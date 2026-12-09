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
