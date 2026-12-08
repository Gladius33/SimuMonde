//! Closed three-section frame inside a neutral reviewed workload envelope.
use crate::command_checkpoint::STATE_LIMIT;

const MAGIC: &[u8; 8] = b"SMREVB01";
const HEADER_SIZE: usize = MAGIC.len() + 3 * 4;
pub const WORKLOAD_TEXT_LIMIT: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Frame<'a> {
    pub reference: &'a [u8],
    pub workload: &'a [u8],
    pub candidate: &'a [u8],
}

impl<'a> Frame<'a> {
    pub fn encode(self) -> Option<Vec<u8>> {
        let sections = [self.reference, self.workload, self.candidate];
        let size = sections.iter().try_fold(HEADER_SIZE, |n, s| {
            (!s.is_empty()).then(|| n.checked_add(s.len())).flatten()
        })?;
        if size > STATE_LIMIT || self.workload.len() > WORKLOAD_TEXT_LIMIT {
            return None;
        }
        let mut result = Vec::with_capacity(size);
        result.extend_from_slice(MAGIC);
        for section in sections {
            result.extend_from_slice(&u32::try_from(section.len()).ok()?.to_le_bytes());
        }
        for section in sections {
            result.extend_from_slice(section);
        }
        Some(result)
    }

    pub fn decode(bytes: &'a [u8]) -> Option<Self> {
        if !(HEADER_SIZE..=STATE_LIMIT).contains(&bytes.len()) || !bytes.starts_with(MAGIC) {
            return None;
        }
        let mut rest = bytes.get(HEADER_SIZE..)?;
        let mut next = |head: usize| {
            let count = u32::from_le_bytes(bytes.get(head..head + 4)?.try_into().ok()?) as usize;
            if count == 0 {
                return None;
            }
            let section = rest.get(..count)?;
            rest = rest.get(count..)?;
            Some(section)
        };
        let reference = next(8)?;
        let workload = next(12)?;
        let candidate = next(16)?;
        (rest.is_empty() && workload.len() <= WORKLOAD_TEXT_LIMIT).then_some(Self {
            reference,
            workload,
            candidate,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewed_frame_is_bounded_and_refuses_missing_or_extra_sections() {
        let frame = Frame {
            reference: b"old",
            workload: b"plan",
            candidate: b"new",
        };
        let valid = frame.encode().unwrap();
        assert_eq!(Frame::decode(&valid), Some(frame));
        for n in 0..valid.len() {
            assert!(Frame::decode(&valid[..n]).is_none());
        }
        for (at, value) in [(0, b'X'), (8, 0), (12, 255), (16, 100)] {
            let mut bad = valid.clone();
            bad[at] = value;
            assert!(Frame::decode(&bad).is_none());
        }
        assert!(Frame::decode(&[valid.as_slice(), b"x"].concat()).is_none());
        assert!(
            Frame {
                workload: &[0; WORKLOAD_TEXT_LIMIT + 1],
                ..frame
            }
            .encode()
            .is_none()
        );
        assert!(
            Frame {
                reference: b"",
                ..frame
            }
            .encode()
            .is_none()
        );
    }
}
