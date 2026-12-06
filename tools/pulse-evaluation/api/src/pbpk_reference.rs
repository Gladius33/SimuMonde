//! Bounded fictional numerical inputs for the operator-pinned PBPK reference.
pub const SCHEMA: &str = "simumonde-pbpk-reference-pair-v1";
pub const MAX_REQUEST: usize = 192;

pub fn parse(raw: &[u8]) -> Option<[u16; 2]> {
    if !raw.is_ascii() || raw.len() > MAX_REQUEST {
        return None;
    }
    let body = std::str::from_utf8(raw).ok()?.strip_suffix('\n')?;
    let mut rows = body.split('\n');
    if rows.next()? != SCHEMA {
        return None;
    }
    let mut scale = |name| {
        let (key, value) = rows.next()?.split_once('\t')?;
        if key != name
            || value.len() > 4
            || value.starts_with('0')
            || !value.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        value
            .parse::<u16>()
            .ok()
            .filter(|n| (850..=1150).contains(n))
    };
    let pair = [
        scale("reference-circulation-permille")?,
        scale("alternate-circulation-permille")?,
    ];
    (pair[0] != pair[1] && rows.next().is_none()).then_some(pair)
}
