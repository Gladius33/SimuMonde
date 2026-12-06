//! A bounded reconstruction record, not a native solver-state archive.

use crate::{
    topp_numerics::{self, BRANCHES, MAX_REPLY, Sample},
    topp_reference::{self, CLOCK, Case, LIMIT, SCOPE},
};
use std::fmt::Write as _;

pub const SAVE_REQUEST: &str = "simumonde-topp-save-observations-v1";
pub const CHECKPOINT: &str = "simumonde-topp-observed-checkpoint-v1";
pub const RESUME_RESULT: &str = "simumonde-topp-observed-resume-v1";
pub const MODEL_SHA256: &str = "e86507d1dc05cbc37d5145eaaafb0ac627ba6f71d69652b3c72a9d129e15851a";
pub const MAX_RECORD: usize = LIMIT + MAX_REPLY + 256;

#[derive(Debug)]
pub struct Reconstruction<'a> {
    pub case: Case,
    pub original_request: &'a [u8],
    pub prior_result: &'a [u8],
    pub at: usize,
    pub traces: [Vec<Sample>; 3],
}

fn uint(s: &str, max: usize) -> Option<usize> {
    if s.is_empty()
        || s.len() > 5
        || (s.len() > 1 && s.starts_with('0'))
        || !s.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    s.parse::<usize>().ok().filter(|n| *n <= max)
}

fn parse(raw: &[u8], reading: bool) -> Option<Reconstruction<'_>> {
    if raw.len() > MAX_RECORD || !raw.is_ascii() {
        return None;
    }
    let text = std::str::from_utf8(raw).ok()?;
    let (meta, data) = text.split_once('\n')?;
    let parts: Vec<_> = meta.split('\t').collect();
    let (day, lengths, phase) = if reading {
        let [
            CHECKPOINT,
            CLOCK,
            MODEL_SHA256,
            day,
            phase,
            request_len,
            trace_len,
        ] = parts.as_slice()
        else {
            return None;
        };
        (day, [request_len, trace_len], Some(*phase))
    } else {
        let [SAVE_REQUEST, day, request_len, trace_len] = parts.as_slice() else {
            return None;
        };
        (day, [request_len, trace_len], None)
    };
    let day = u16::try_from(uint(day, usize::from(topp_reference::HORIZON))?).ok()?;
    let rl = uint(lengths[0], LIMIT)?;
    let tl = uint(lengths[1], MAX_REPLY)?;
    if data.len() != rl.checked_add(tl)? {
        return None;
    }
    let (req, trace) = data.as_bytes().split_at(rl);
    let case = topp_reference::parse(req)?;
    let traces = topp_numerics::verify(trace, &case)?;
    let at = case.grid().binary_search(&day).ok()?;
    if at == 0 || at + 1 == case.grid().len() {
        return None;
    }
    let c = Reconstruction {
        case,
        original_request: req,
        prior_result: trace,
        at,
        traces,
    };
    if phase.is_some_and(|p| p != c.phase()) {
        return None;
    }
    Some(c)
}

impl Reconstruction<'_> {
    pub fn day(&self) -> u16 {
        self.case.grid()[self.at]
    }

    pub fn phase(&self) -> &'static str {
        if self.day() <= self.case.frontier() {
            "parameter-change-not-applied"
        } else {
            "parameter-change-applied"
        }
    }

    fn header(&self, schema: &str) -> String {
        format!(
            "{schema}\t{SCOPE}\t{CLOCK}\t{}\t{}\n",
            self.day(),
            self.phase()
        )
    }

    /// The native worker receives the prevalidated contract and only the three observed values
    /// per branch at the selected boundary, never the trusted previous suffix.
    pub fn worker_input(&self) -> Vec<u8> {
        let mut result = self.header("simumonde-topp-observed-worker-v1");
        for (arm, trace) in BRANCHES.into_iter().zip(&self.traces) {
            let [g, i, b] = trace[self.at].state.0;
            let _ = writeln!(result, "boundary\t{arm}\t{g:.16e}\t{i:.16e}\t{b:.16e}");
        }
        let mut result = result.into_bytes();
        result.extend_from_slice(self.original_request);
        result
    }

    pub fn checkpoint_bytes(&self) -> Vec<u8> {
        let mut result = format!(
            "{CHECKPOINT}\t{CLOCK}\t{MODEL_SHA256}\t{}\t{}\t{}\t{}\n",
            self.day(),
            self.phase(),
            self.original_request.len(),
            self.prior_result.len()
        )
        .into_bytes();
        result.extend_from_slice(self.original_request);
        result.extend_from_slice(self.prior_result);
        result
    }

    /// Requires exact characters against the authorized stored trace. Tolerance was already
    /// applied independently to the retained full result. A fresh divergence is not hidden.
    pub fn expected_suffix(&self) -> Option<Vec<u8>> {
        let mut out = self.header(RESUME_RESULT);
        let mut lines = std::str::from_utf8(self.prior_result).ok()?.lines();
        lines.next()?;
        writeln!(out, "{}", lines.next()?).ok()?;
        for _ in BRANCHES {
            for j in 0..self.case.grid().len() {
                let row = lines.next()?;
                if j > self.at {
                    writeln!(out, "{row}").ok()?;
                }
            }
        }
        writeln!(
            out,
            "complete\t{}",
            BRANCHES.len() * (self.case.grid().len() - self.at - 1)
        )
        .ok()?;
        Some(out.into_bytes())
    }
}

pub fn save(raw: &[u8]) -> Option<Vec<u8>> {
    Some(parse(raw, false)?.checkpoint_bytes())
}

pub fn read(raw: &[u8]) -> Option<Reconstruction<'_>> {
    let c = parse(raw, true)?;
    (c.checkpoint_bytes() == raw).then_some(c)
}
