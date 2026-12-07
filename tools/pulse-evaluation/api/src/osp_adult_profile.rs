//! Fictional profile generation only, with an explicit bounded population family.
pub const SCHEMA: &str = "simumonde-osp-fictional-adult-profile-v1";
pub const ENGINE: &str = "osp-adult-physiology-12.3.173";
pub const SCOPE: &str = "fictional-adult-anatomy-generation-only";
pub const LIMIT: u64 = 4096;
const RESULT: &str = "simumonde-osp-fictional-adult-profile-native-v1";
const IDENTITY: &str =
    "identity\tPK-Sim-12.3.173\taec61433ddddf39ec5c832bda90a6977a25ea5427e77edc08f2d97a751fe1469";
const DISTRIBUTED: &str = "a88c28cda789bba902c98df5316f20cfe98af5b3272c22fae4e74390d8618df8";
const DERIVED: &str = "355bee44cdc52183751e5a862f969fdfe435bc86a7068f6d39dd499d69a09b9a";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Profile {
    pub age: u32,
    pub height_cm: u32,
    pub weight_kg: u32,
    pub seed: u32,
}

fn positive(line: &str, leader: &str, min: u32, max: u32) -> Option<u32> {
    let val = line.strip_prefix(leader)?;
    if val.starts_with('0') || val.len() > 9 || !val.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    val.parse().ok().filter(|n| (min..=max).contains(n))
}

pub fn parse(input: &[u8]) -> Option<Profile> {
    if input.len() > 256 || !input.is_ascii() {
        return None;
    }
    let body = std::str::from_utf8(input).ok()?.strip_suffix('\n')?;
    let mut rows = body.split('\n');
    if rows.next()? != SCHEMA || !matches!(rows.next()?, "sex-model\tmale" | "sex-model\tfemale") {
        return None;
    }
    let age = positive(rows.next()?, "age-years\t", 18, 65)?;
    let height_cm = positive(rows.next()?, "height-cm\t", 145, 205)?;
    let weight_kg = positive(rows.next()?, "weight-kg\t", 45, 125)?;
    let seed = positive(rows.next()?, "seed\t", 1, 999_999_999)?;
    (rows.next().is_none()).then_some(Profile {
        age,
        height_cm,
        weight_kg,
        seed,
    })
}

fn digest<'a>(line: &'a str, group: &str, topology: &str) -> Option<&'a str> {
    let mut columns = line.split('\t');
    if columns.next()? != group || columns.next()? != topology {
        return None;
    }
    let value = columns.next()?;
    (value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        && columns.next().is_none())
    .then_some(value)
}

fn observation(line: &str, name: &str, units: &str, category: &str) -> Option<f64> {
    let mut values = line.split('\t');
    if values.next()? != "measure" || values.next()? != name {
        return None;
    }
    let raw = values.next()?;
    if raw.len() > 40 || !raw.as_bytes().first()?.is_ascii_digit() {
        return None;
    }
    let number: f64 = raw.parse().ok()?;
    (number.is_finite()
        && number > 0.
        && values.next()? == units
        && values.next()? == category
        && values.next().is_none())
    .then_some(number)
}

pub fn verify(profile: Profile, raw: &[u8]) -> bool {
    fn check(profile: Profile, raw: &[u8]) -> Option<()> {
        if raw.len() as u64 > LIMIT || !raw.is_ascii() {
            return None;
        }
        let mut rows = std::str::from_utf8(raw)
            .ok()?
            .strip_suffix('\n')?
            .split('\n');
        if rows.next()? != RESULT
            || rows.next()? != IDENTITY
            || rows.next()? != format!("seed\t{}", profile.seed)
            || rows.next()? != "groups\t96\t53"
        {
            return None;
        }
        let source = digest(rows.next()?, "distributed", DISTRIBUTED)?;
        let formula = digest(rows.next()?, "derived", DERIVED)?;
        if source == formula {
            return None;
        }
        let age = observation(rows.next()?, "age", "year(s)", "distributed")?;
        let height = observation(rows.next()?, "height", "dm", "distributed")?;
        let weight = observation(rows.next()?, "weight", "kg", "derived")?;
        let liver = observation(rows.next()?, "liver_volume", "l", "distributed")?;
        if age != f64::from(profile.age)
            || (height - f64::from(profile.height_cm) / 10.0).abs() >= 1e-10
            || (weight - f64::from(profile.weight_kg)).abs() >= 0.0003
            || liver >= 10.0
        {
            return None;
        }
        (rows.next()? == "complete\ttwo-exact-fresh-generations\tno-model-no-disease-no-treatment"
            && rows.next().is_none())
        .then_some(())
    }
    check(profile, raw).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pksim_adult_profile_verifies_units_and_refuses_derived_parameter_overclaim() {
        let request = format!(
            "{SCHEMA}\nsex-model\tfemale\nage-years\t55\nheight-cm\t162\nweight-kg\t68\nseed\t11221\n"
        );
        let p = parse(request.as_bytes()).unwrap();
        let reply = format!(
            "{RESULT}\n{IDENTITY}\nseed\t11221\ngroups\t96\t53\ndistributed\t{DISTRIBUTED}\t{}\nderived\t{DERIVED}\t{}\nmeasure\tage\t55\tyear(s)\tdistributed\nmeasure\theight\t16.2\tdm\tdistributed\nmeasure\tweight\t68.00000048365021\tkg\tderived\nmeasure\tliver_volume\t1.8\tl\tdistributed\ncomplete\ttwo-exact-fresh-generations\tno-model-no-disease-no-treatment\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        assert!(verify(p, reply.as_bytes()));
        for invalid in [
            reply.replace("16.2\tdm", "162\tdm"),
            reply.replace("68.00000048365021\tkg\tderived", "68\tkg\tdistributed"),
            reply.replace("no-disease", "disease"),
            reply.replace("96\t53", "97\t52"),
        ] {
            assert!(!verify(p, invalid.as_bytes()));
        }
        for invalid in [
            request.replace("age-years", "date-of-birth"),
            request.replace("\t55\n", "\t75\n"),
            format!("{request}diagnosis\tfiction\n"),
            request.replace("height-cm", "height-m"),
        ] {
            assert!(parse(invalid.as_bytes()).is_none());
        }
    }
}
