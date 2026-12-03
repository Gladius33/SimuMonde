//! Identifiers for fictional simulation fixtures, not real people or records.

use core::{fmt, str::FromStr};

/// An ASCII identifier in the reserved `sim-` namespace. The suffix contains
/// lowercase letters, digits, or single hyphens between those characters.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SyntheticSubjectId {
    bytes: [u8; Self::MAX_LEN],
    len: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubjectIdError {
    Length,
    Prefix,
    Syntax,
}

impl SyntheticSubjectId {
    pub const MIN_LEN: usize = 5;
    pub const MAX_LEN: usize = 32;

    pub const fn parse(value: &str) -> Result<Self, SubjectIdError> {
        let input = value.as_bytes();
        if input.len() < Self::MIN_LEN || input.len() > Self::MAX_LEN {
            return Err(SubjectIdError::Length);
        }
        if input[0] != b's' || input[1] != b'i' || input[2] != b'm' || input[3] != b'-' {
            return Err(SubjectIdError::Prefix);
        }
        let mut bytes = [0; Self::MAX_LEN];
        let mut i = 0;
        while i < input.len() {
            let byte = input[i];
            if i >= 4
                && !(byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || (byte == b'-' && input[i - 1] != b'-' && i + 1 < input.len()))
            {
                return Err(SubjectIdError::Syntax);
            }
            bytes[i] = byte;
            i += 1;
        }
        Ok(Self {
            bytes,
            len: input.len() as u8,
        })
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..usize::from(self.len)])
            .expect("validated ASCII subject identifier")
    }
}

impl FromStr for SyntheticSubjectId {
    type Err = SubjectIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl fmt::Display for SyntheticSubjectId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.as_str())
    }
}

impl fmt::Debug for SyntheticSubjectId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_tuple("SyntheticSubjectId")
            .field(&self.as_str())
            .finish()
    }
}

/// A subject explicitly marked as a fictional adult fixture. This tag
/// supplies no age, medical characteristics, or reference values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntheticAdult {
    id: SyntheticSubjectId,
}

impl SyntheticAdult {
    pub const fn new(id: SyntheticSubjectId) -> Self {
        Self { id }
    }

    pub const fn id(self) -> SyntheticSubjectId {
        self.id
    }
}

/// Stable built-in fixture for deterministic standalone examples.
pub const BUILTIN_ADULT: SyntheticAdult =
    SyntheticAdult::new(match SyntheticSubjectId::parse("sim-adult-demo-01") {
        Ok(id) => id,
        Err(_) => panic!("invalid built-in synthetic fixture identifier"),
    });

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_ascii_boundaries_and_stable_fixture() {
        let id = SyntheticSubjectId::parse("sim-a").unwrap();
        assert_eq!(id.as_str(), "sim-a");
        let longest = "sim-abcdefghijklmnopqrstuvwxyz12";
        assert_eq!(longest.len(), SyntheticSubjectId::MAX_LEN);
        assert_eq!(
            SyntheticSubjectId::parse(longest).unwrap().as_str(),
            longest
        );
        let fixture = BUILTIN_ADULT.id();
        assert_eq!(fixture.as_str(), "sim-adult-demo-01");
        assert_eq!(fixture.as_str().parse(), Ok(fixture));
        assert_eq!(SyntheticAdult::new(fixture), BUILTIN_ADULT);
    }

    #[test]
    fn rejects_noncanonical_or_out_of_namespace_ids() {
        use SubjectIdError::{Length, Prefix, Syntax};
        for (invalid, error) in [
            ("", Length),
            ("sim-", Length),
            ("sim-abcdefghijklmnopqrstuvwxyz123", Length),
            ("SIM-a", Prefix),
            ("real-adult", Prefix),
            ("sim-A", Syntax),
            ("sim-é", Syntax),
            ("sim-a b", Syntax),
            ("sim-a\n", Syntax),
            ("sim-a\0b", Syntax),
            ("sim-a/b", Syntax),
            ("sim-a_b", Syntax),
            ("sim--a", Syntax),
            ("sim-a--b", Syntax),
            ("sim-a-", Syntax),
        ] {
            assert_eq!(
                SyntheticSubjectId::parse(invalid),
                Err(error),
                "{invalid:?}"
            );
        }
    }
}
