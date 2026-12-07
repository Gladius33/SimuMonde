//! Constrained profile projection onto one unchanged pharmacokinetic fixture.
use crate::osp_adult_profile::{Profile, parse as parse_profile};

pub const SCHEMA: &str = "simumonde-osp-fictional-profile-to-known-pkml-v1";
pub const ENGINE: &str = "osp-profile-known-pkml-12.3.173";
pub const SCOPE: &str = "fictional-adult-fixed-pkml-numerical-comparison-only";
pub const LIMIT: u64 = 4096;
pub(crate) const FIXTURE_ID: &str = "osp-r-aciclovir-export-570728bf";
pub(crate) const SOURCE_PINS: &str = concat!(
    "identity\t9c2d589dfd85b0f7b07282926d2a594456f0323163c5aee50229778c54378567",
    "\taec61433ddddf39ec5c832bda90a6977a25ea5427e77edc08f2d97a751fe1469"
);
pub(crate) const BASELINE: &str =
    "1febe33263c7b4948bf136599d205d14d1b7b2c83ed8d484e7889d919ae2dd17";

pub struct Plan<'a> {
    pub profile_wire: &'a [u8],
    profile: Profile,
    sex: &'a str,
}

pub fn parse(input: &[u8]) -> Option<Plan<'_>> {
    if input.len() > 385 || !input.is_ascii() {
        return None;
    }
    let input = std::str::from_utf8(input).ok()?;
    let (meta, body) = input.split_once("\n\n")?;
    let (tag, fixture) = meta.split_once('\n')?;
    if tag != SCHEMA || fixture.strip_prefix("fixture\t")? != FIXTURE_ID {
        return None;
    }
    let profile = parse_profile(body.as_bytes())?;
    let sex = body.split('\n').nth(1)?.strip_prefix("sex-model\t")?;
    Some(Plan {
        profile_wire: body.as_bytes(),
        profile,
        sex,
    })
}

pub(crate) fn digest<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let val = line.strip_prefix(label)?;
    (val.len() == 64
        && val
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')))
    .then_some(val)
}

pub(crate) fn count(value: &str) -> Option<u16> {
    let n: u16 = value.parse().ok()?;
    (n <= 491 && n.to_string() == value).then_some(n)
}

pub fn verify(plan: &Plan<'_>, output: &[u8]) -> bool {
    fn check(plan: &Plan<'_>, output: &[u8]) -> Option<()> {
        if output.len() as u64 > LIMIT || !output.is_ascii() {
            return None;
        }
        let mut rows = std::str::from_utf8(output)
            .ok()?
            .strip_suffix('\n')?
            .split('\n');
        if rows.next()? != "simumonde-known-pkml-adult-projection-native-v1"
            || rows.next()? != SOURCE_PINS
        {
            return None;
        }
        let p = plan.profile;
        let profile_token = format!(
            "profile\t{}\t{}\t{}\t{}\t{}",
            plan.sex, p.age, p.height_cm, p.weight_kg, p.seed
        );
        if rows.next()? != profile_token || rows.next()? != "projection\t96\t53\t0\t0" {
            return None;
        }
        digest(rows.next()?, "source\t")?;
        if digest(rows.next()?, "baseline\t")? != BASELINE {
            return None;
        }
        let candidate = digest(rows.next()?, "projected\t")?;
        let (_, total, observers, left, right) = {
            let mut fields = rows.next()?.split('\t');
            let values = (
                fields.next()?,
                fields.next()?,
                fields.next()?,
                fields.next()?,
                fields.next()?,
            );
            if values.0 != "compared" || fields.next().is_some() {
                return None;
            }
            values
        };
        if total != "491"
            || observers != "2"
            || ((count(left)? + count(right)? > 0) != (candidate != BASELINE))
        {
            return None;
        }
        (rows.next()? == "complete\ttwo-exact-fresh-comparisons\tno-disease-no-treatment-inference"
            && rows.next().is_none())
        .then_some(())
    }
    check(plan, output).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pksim_projection_routes_one_explicit_fixture_and_rejects_mismatched_profile_receipts() {
        let request = format!(
            "{SCHEMA}\nfixture\t{FIXTURE_ID}\n\nsimumonde-osp-fictional-adult-profile-v1\nsex-model\tfemale\nage-years\t55\nheight-cm\t162\nweight-kg\t68\nseed\t11221\n"
        );
        let p = parse(request.as_bytes()).unwrap();
        let reply = format!(
            "simumonde-known-pkml-adult-projection-native-v1\n{SOURCE_PINS}\nprofile\tfemale\t55\t162\t68\t11221\nprojection\t96\t53\t0\t0\nsource\t{}\nbaseline\t{BASELINE}\nprojected\t{}\ncompared\t491\t2\t488\t489\ncomplete\ttwo-exact-fresh-comparisons\tno-disease-no-treatment-inference\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        assert!(verify(&p, reply.as_bytes()));
        for invalid in [
            reply.replace("female\t55", "female\t56"),
            reply.replace("female\t55", "male\t55"),
            reply.replace("96\t53\t0\t0", "96\t53\t1\t0"),
            reply.replace("491\t2\t488", "490\t2\t488"),
            reply.replace("488\t489", "0\t0"),
        ] {
            assert!(!verify(&p, invalid.as_bytes()));
        }
        assert!(parse(request.replace(FIXTURE_ID, "/path/file").as_bytes()).is_none());
        assert!(parse(format!("{request}dose\t1\n").as_bytes()).is_none());
    }
}
