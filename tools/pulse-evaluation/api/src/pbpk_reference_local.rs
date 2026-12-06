use std::{ffi::OsString, io::Read as _};

const SCHEMA: &str = "simumonde-pbpk-reference-pair-v1";
const SCOPE: &str = "fictional-numerical-reference-only";
const MODEL: &str = "29f3feccb710c0c4c9e832da89c63b68d8c356809dd12fdc6f1d585d679a0fe9";
const MAX_REQUEST: usize = 192;

fn parse(raw: &[u8]) -> Option<[u16; 2]> {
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

pub(crate) fn serve(args: &[OsString], check: bool) -> Result<String, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take((MAX_REQUEST + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|_| "invalid-document")?;
    let pair = parse(&raw).ok_or("invalid-document")?;
    if check && args.is_empty() {
        return Ok(format!(
            "simumonde-pbpk-reference-preflight-v1\t{SCOPE}\t{MODEL}\t{}\t{}\tnot-executed\n",
            pair[0], pair[1]
        ));
    }
    Err("native-reference-unavailable")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn published_pbpk_reference_accepts_only_distinct_abstract_input_profiles() {
        let good = format!(
            "{SCHEMA}\nreference-circulation-permille\t940\nalternate-circulation-permille\t1060\n"
        );
        assert_eq!(parse(good.as_bytes()), Some([940, 1060]));
        for bad in [
            good.replace("1060", "940"),
            good.replace("940", "0940"),
            good.replace("940", "799"),
            good.replace("940", "nan"),
            good.replace("reference-circulation-permille", "patient-weight"),
            good.replace("alternate-circulation-permille", "dose"),
            format!("{good}model\t/other-model\n"),
        ] {
            assert_eq!(parse(bad.as_bytes()), None);
        }
    }
}
