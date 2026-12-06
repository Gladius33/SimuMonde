//! Bounded fictional numerical inputs for the operator-pinned PBPK reference.
pub const SCHEMA: &str = "simumonde-pbpk-reference-pair-v1";
pub const MAX_REQUEST: usize = 192;

pub const MODEL_SHA256: &str =
    "29f3feccb710c0c4c9e832da89c63b68d8c356809dd12fdc6f1d585d679a0fe9";
pub const SCOPE: &str = "fictional-numerical-reference-only";
const CHANNELS: [(&str, &str); 4] = [
    ("venous-plasma", "Cve_icg"),
    ("arterial-plasma", "Car_icg"),
    ("liver-plasma", "Cli_plasma_icg"),
    ("liver-cell", "LI__icg"),
];

/// A declaration, not provider discovery or a numerical result.
pub fn describe() -> String {
    use std::fmt::Write as _;
    let mut result = format!(
        "simumonde-pbpk-reference-contract-v1\t{SCOPE}\tnot-executed\n\
         request\t{SCHEMA}\n\
         result\tsimumonde-pbpk-reference-native-v1\n\
         model-sha256\t{MODEL_SHA256}\n\
         engine\troadrunner\t2.11.0\tprovider-availability-unchecked\n\
         profile\treference-circulation-permille\t850\t1150\n\
         profile\talternate-circulation-permille\t850\t1150\n\
         profile-policy\tdistinct-integers\n\
         grid\thalf-model-minute\t0\t40\t1\n\
         algorithm\tCVODE\n\
         algorithm\tRK45\n"
    );
    for (index, (id, source)) in CHANNELS.iter().enumerate() {
        writeln!(result, "channel\t{index}\t{id}\t{source}\tnormalized-ratio").unwrap();
    }
    result.push_str("excludes\tpatient\tdisease\tadministration\ttreatment\toutcome\n");
    result
}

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
