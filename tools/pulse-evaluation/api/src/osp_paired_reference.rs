//! Two explicitly authored inputs to one fixed numerical fixture, not treatments.
use crate::osp_adult_profile::{Profile, parse as parse_profile};
use crate::osp_profile_projection::{BASELINE, FIXTURE_ID, SOURCE_PINS, count, digest};

pub const SCHEMA: &str = "simumonde-osp-fictional-paired-pkml-input-v1";
pub const ENGINE: &str = "osp-paired-known-pkml-12.3.173";
pub const SCOPE: &str = "fictional-adult-fixed-pkml-two-input-exposure-only";
pub const LIMIT: u64 = 4096;

pub struct Plan<'a> {
    pub profile_wire: &'a [u8],
    pub first: u16,
    pub second: u16,
    profile: Profile,
    sex: &'a str,
}

fn scale(value: &str) -> Option<u16> {
    let n: u16 = value.parse().ok()?;
    (n <= 1000 && n.to_string() == value).then_some(n)
}

pub fn parse(input: &[u8]) -> Option<Plan<'_>> {
    if input.len() > 465 || !input.is_ascii() {
        return None;
    }
    let input = std::str::from_utf8(input).ok()?;
    let (meta, body) = input.split_once("\n\n")?;
    let mut headers = meta.split('\n');
    if headers.next()? != SCHEMA || headers.next()?.strip_prefix("fixture\t")? != FIXTURE_ID {
        return None;
    }
    let first = scale(headers.next()?.strip_prefix("input-a-permille\t")?)?;
    let second = scale(headers.next()?.strip_prefix("input-b-permille\t")?)?;
    if first == second || headers.next().is_some() {
        return None;
    }
    let profile = parse_profile(body.as_bytes())?;
    let sex = body.split('\n').nth(1)?.strip_prefix("sex-model\t")?;
    Some(Plan {
        profile_wire: body.as_bytes(),
        first,
        second,
        profile,
        sex,
    })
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
        if rows.next()? != "simumonde-known-pkml-paired-input-native-v1"
            || rows.next()? != SOURCE_PINS
        {
            return None;
        }
        let p = plan.profile;
        let expected = format!(
            "profile\t{}\t{}\t{}\t{}\t{}",
            plan.sex, p.age, p.height_cm, p.weight_kg, p.seed
        );
        let inputs = format!("inputs\t{}\t{}", plan.first, plan.second);
        if rows.next()? != expected
            || rows.next()? != inputs
            || rows.next()? != "projection\t96\t96\t53\t0\t0\tfixed-time"
        {
            return None;
        }
        digest(rows.next()?, "source\t")?;
        if digest(rows.next()?, "baseline\t")? != BASELINE {
            return None;
        }
        let ta = digest(rows.next()?, "trace-a\t")?;
        let tb = digest(rows.next()?, "trace-b\t")?;
        if ta == tb {
            return None;
        }
        let mut fields = rows.next()?.strip_prefix("compare\t491\t2\t")?.split('\t');
        for _ in 0..2 {
            let less = count(fields.next()?)?;
            let more = count(fields.next()?)?;
            if !(1..=491).contains(&(less + more))
                || (plan.first == 0 && more != 0)
                || (plan.second == 0 && less != 0)
            {
                return None;
            }
        }
        let zero = format!("zero\t{}\t{}", plan.first == 0, plan.second == 0);
        (fields.next().is_none()
            && rows.next()? == zero
            && rows.next()? == "complete\ttwo-exact-fresh-pairs\tno-disease-no-treatment-inference"
            && rows.next().is_none())
        .then_some(())
    }
    check(plan, output).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pksim_paired_route_binds_both_ordered_controls_and_omits_raw_values() {
        let request = format!(
            "{SCHEMA}\nfixture\t{FIXTURE_ID}\ninput-a-permille\t0\ninput-b-permille\t500\n\nsimumonde-osp-fictional-adult-profile-v1\nsex-model\tfemale\nage-years\t44\nheight-cm\t164\nweight-kg\t67\nseed\t42\n"
        );
        let p = parse(request.as_bytes()).unwrap();
        let reply = format!(
            "simumonde-known-pkml-paired-input-native-v1\n{SOURCE_PINS}\nprofile\tfemale\t44\t164\t67\t42\ninputs\t0\t500\nprojection\t96\t96\t53\t0\t0\tfixed-time\nsource\t{}\nbaseline\t{BASELINE}\ntrace-a\t{}\ntrace-b\t{}\ncompare\t491\t2\t490\t0\t487\t0\nzero\ttrue\tfalse\ncomplete\ttwo-exact-fresh-pairs\tno-disease-no-treatment-inference\n",
            "a".repeat(64),
            "b".repeat(64),
            "c".repeat(64)
        );
        assert!(verify(&p, reply.as_bytes()));
        for invalid in [
            reply.replace("profile\tfemale\t44", "profile\tfemale\t45"),
            reply.replace("inputs\t0\t500", "inputs\t500\t0"),
            reply.replace("fixed-time", "variable-time"),
            reply.replace("490\t0\t487", "490\t1\t487"),
            reply.replace("487\t0", "0\t0"),
            reply.replace("zero\ttrue", "zero\tfalse"),
            format!("{reply}raw-concentrations\t1\n"),
        ] {
            assert!(!verify(&p, invalid.as_bytes()));
        }
        for invalid in [
            request.replace(FIXTURE_ID, "/model/path"),
            request.replace("input-b-permille\t500", "input-b-permille\t0"),
            request.replace("input-a-permille\t0", "input-a-permille\t00"),
            request.replace("input-b-permille\t500", "input-b-permille\t1001"),
            format!("{request}dose\t1\n"),
        ] {
            assert!(parse(invalid.as_bytes()).is_none());
        }
    }
}
