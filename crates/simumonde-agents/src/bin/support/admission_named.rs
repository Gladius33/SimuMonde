use simumonde_agents::admission::venue::map::MAX_ADMISSION_PLACES;
use std::io::Read;

const BYTE_LIMIT: usize = 4096;
const HEADER: &str = "SM-NEUTRAL-PLACE-ALIASES-V1";
const INVALID: &str = "invalid or incomplete neutral place aliases";

pub(super) struct Identity {
    pub label: String,
    pub geometry: [u64; 4],
    pub default_limit: u32,
}

fn decimal(token: &str) -> Option<usize> {
    if token.is_empty()
        || !token.bytes().all(|c| c.is_ascii_digit())
        || (token.len() > 1 && token.starts_with('0'))
    {
        return None;
    }
    token.parse().ok()
}

fn axis(token: &str) -> Option<u64> {
    let n: f64 = token.parse().ok()?;
    (n.is_finite() && n.to_bits() != (-0.0f64).to_bits()).then(|| n.to_bits())
}

fn alias(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 32
        && label.as_bytes()[0].is_ascii_lowercase()
        && label
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
        && label
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !label.contains("--")
}

pub(super) fn read(input: impl Read) -> Result<Vec<Identity>, String> {
    let mut bytes = Vec::new();
    input
        .take((BYTE_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() > BYTE_LIMIT
        || !bytes
            .iter()
            .all(|&b| b == b'\n' || b == b'\t' || b.is_ascii_graphic())
    {
        return Err(INVALID.into());
    }
    let raw = std::str::from_utf8(&bytes).map_err(|_| INVALID)?;
    let mut lines = raw.strip_suffix('\n').ok_or(INVALID)?.split('\n');
    if lines.next() != Some(HEADER) {
        return Err(INVALID.into());
    }
    let mut identities: Vec<Identity> = Vec::new();
    for row in lines {
        let fields: Vec<_> = row.split('\t').collect();
        let ["alias", id, label, x, y, width, height, limit] = fields.as_slice() else {
            return Err(INVALID.into());
        };
        if identities.len() == MAX_ADMISSION_PLACES
            || decimal(id) != Some(identities.len())
            || !alias(label)
            || identities.iter().any(|old| old.label == *label)
        {
            return Err(INVALID.into());
        }
        let geometry = [
            axis(x).ok_or(INVALID)?,
            axis(y).ok_or(INVALID)?,
            axis(width).ok_or(INVALID)?,
            axis(height).ok_or(INVALID)?,
        ];
        let default_limit = u32::try_from(decimal(limit).ok_or(INVALID)?).map_err(|_| INVALID)?;
        identities.push(Identity {
            label: (*label).to_owned(),
            geometry,
            default_limit,
        });
    }
    if identities.is_empty() {
        return Err(INVALID.into());
    }
    Ok(identities)
}
