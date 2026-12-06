use crate::osp_local::{bounded_child, trusted_path};
use std::{
    ffi::OsString,
    io::Read as _,
    process::{Command, Stdio},
};

const SCHEMA: &str = "simumonde-pbpk-reference-pair-v1";
const SCOPE: &str = "fictional-numerical-reference-only";
const MODEL: &str = "29f3feccb710c0c4c9e832da89c63b68d8c356809dd12fdc6f1d585d679a0fe9";
const MAX_REQUEST: usize = 192;
const MAX_REPLY: usize = 20 * 1024;
const CELLS: usize = 41;
const CHANNELS: usize = 4;
const INIT: [f64; CHANNELS] = [1., 0., 0., 0.];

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
    if check {
        return Err("preflight-takes-no-native-paths");
    }
    let [python, script, module, python_lib, model] = args else {
        return Err("expected-five-operator-paths");
    };
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("native-platform-unavailable");
    }
    let python = trusted_path(python, false)?;
    let script = trusted_path(script, false)?;
    let module = trusted_path(module, true)?;
    let python_lib = trusted_path(python_lib, true)?;
    let model = trusted_path(model, false)?;
    if script.file_name().and_then(|n| n.to_str()) != Some("worker_pbpk_reference_stdio.py") {
        return Err("unexpected-operator-helper");
    }
    let child = Command::new(python)
        .env_clear()
        .env("LC_ALL", "C")
        .env("PYTHONPATH", module)
        .env("LD_LIBRARY_PATH", python_lib)
        .args(["-B", "-s"])
        .arg(&script)
        .arg(&model)
        .current_dir(script.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "native-worker-unavailable")?;
    let reply = bounded_child(child, &raw, MAX_REPLY as u64)?;
    if !verify(&reply, pair) {
        return Err("native-reference-did-not-verify");
    }
    String::from_utf8(reply).map_err(|_| "native-reference-did-not-verify")
}

fn verify(raw: &[u8], pair: [u16; 2]) -> bool {
    let checked = || -> Option<()> {
        if raw.len() > MAX_REPLY || !raw.is_ascii() {
            return None;
        }
        let mut rows = std::str::from_utf8(raw)
            .ok()?
            .strip_suffix('\n')?
            .split('\n');
        if rows.next()? != format!("simumonde-pbpk-reference-native-v1\t2.11.0\t{MODEL}\t{SCOPE}")
            || rows.next()?
                != "columns\tprofile\thalf-model-minute\tcvode-4-normalized\trk45-4-normalized"
        {
            return None;
        }
        let mut reference = [[0.; CHANNELS]; CELLS];
        let mut distinct = false;
        for (arm, scale) in pair.into_iter().enumerate() {
            let mut changed = false;
            for (step, previous) in reference.iter_mut().enumerate() {
                let mut fields = rows.next()?.split('\t');
                if fields.next()? != "row"
                    || fields.next()? != scale.to_string()
                    || fields.next()? != step.to_string()
                {
                    return None;
                }
                let mut values = [0.; CHANNELS * 2];
                for value in &mut values {
                    let s = fields.next()?;
                    if s.len() > 32 {
                        return None;
                    }
                    *value = s.parse::<f64>().ok()?;
                    if !(-1e-9..16.).contains(value) {
                        return None;
                    }
                }
                if fields.next().is_some() {
                    return None;
                }
                for (i, start) in INIT.iter().enumerate() {
                    let (a, b) = (values[i], values[i + CHANNELS]);
                    if (a - b).abs() > 2e-6 || (step == 0 && (a != *start || b != *start)) {
                        return None;
                    }
                    changed |= (a - start).abs() > 2e-6;
                    if arm == 0 {
                        previous[i] = a;
                    } else {
                        distinct |= (a - previous[i]).abs() > 2e-6;
                    }
                }
            }
            if !changed {
                return None;
            }
        }
        (distinct
            && rows.next()? == "complete\t82\tno-patient-treatment-or-outcomes"
            && rows.next().is_none())
        .then_some(())
    };
    checked().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn published_pbpk_reference_checks_every_pair_row_before_returning_bytes() {
        use std::fmt::Write as _;
        let mut good = format!("simumonde-pbpk-reference-native-v1\t2.11.0\t{MODEL}\t{SCOPE}\n");
        good.push_str(
            "columns\tprofile\thalf-model-minute\tcvode-4-normalized\trk45-4-normalized\n",
        );
        for (arm, value) in [(940, "0.5"), (1060, "0.6")] {
            for step in 0..CELLS {
                let v = if step == 0 { "1" } else { value };
                writeln!(good, "row\t{arm}\t{step}\t{v}\t0\t0\t0\t{v}\t0\t0\t0").unwrap();
            }
        }
        good.push_str("complete\t82\tno-patient-treatment-or-outcomes\n");
        assert!(verify(good.as_bytes(), [940, 1060]));
        for bad in [
            good.replacen("\t0.6\t0\t0\t0", "\t0.7\t0\t0\t0", 1),
            good.replace("\t0.6\t", "\t0.5\t"),
            good.replacen("row\t940\t4\t", "row\t940\t9\t", 1),
            good.replacen("\t0.5\t", "\tNaN\t", 1),
            good.replace(MODEL, "unknown-model"),
            good.trim_end().to_owned(),
        ] {
            assert!(!verify(bad.as_bytes(), [940, 1060]));
        }
    }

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
