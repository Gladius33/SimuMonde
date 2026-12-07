//! Exact local numerical witness. No dynamic model, subject, or dose fields.
pub const SCHEMA: &str = "simumonde-known-pkml-reference-request-v1";
pub const ENGINE: &str = "osp-pkml-reference-12.4.5";
pub const SCOPE: &str = "fixed-published-pkml-numerical-reference-only";
pub const WORKER_LIMIT: u64 = 512;

pub const REQUEST: &str = concat!(
    "simumonde-known-pkml-reference-request-v1\n",
    "fixture\tosp-r-aciclovir-export-570728bf\n",
);
const KNOWN_PROOF: &str = concat!(
    "simumonde-known-pkml-worker-proof-v1\n",
    "fixture\t9c2d589dfd85b0f7b07282926d2a594456f0323163c5aee50229778c54378567\n",
    "runtime\td74aad1b45c5431e8ef3165ce13bd5ea507a93ff0f7e92b995b4444cead3a51b\n",
    "points\t491\t2\t1473\tbinary32\n",
    "managed\t1febe33263c7b4948bf136599d205d14d1b7b2c83ed8d484e7889d919ae2dd17\n",
    "translated\t1df1c8b9ded7915c685362ab5fd976297c11b97a7ad290116e08dbe84bd2e0bf\n",
    "complete\texact-fresh-repeat\tno-tolerance-reduction\tno-clinical-inference\n",
);

pub fn accepts(request: &[u8]) -> bool {
    request == REQUEST.as_bytes()
}

pub fn verify(report: &[u8]) -> bool {
    report == KNOWN_PROOF.as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_pkml_contract_refuses_alternate_models_omitted_cases_and_forged_accounting() {
        assert!(accepts(REQUEST.as_bytes()));
        assert!(verify(KNOWN_PROOF.as_bytes()));
        for invalid in [
            REQUEST.replace("osp-r-aciclovir-export-570728bf", "neighbor"),
            REQUEST.replace("fixture", "dose"),
            format!("{REQUEST}patient\tfictional\n"),
            REQUEST.replace('\n', "\r\n"),
        ] {
            assert!(!accepts(invalid.as_bytes()));
        }
        for uncertain in [
            KNOWN_PROOF.replace("1473", "1472"),
            KNOWN_PROOF.replace("1df1c8", "000000"),
            KNOWN_PROOF.replace("exact-fresh-repeat", "once"),
            KNOWN_PROOF.replace("no-tolerance-reduction", "tolerance-reduced"),
            KNOWN_PROOF.replace("no-clinical-inference", "clinical-inference"),
            format!("{KNOWN_PROOF}\n"),
        ] {
            assert!(!verify(uncertain.as_bytes()));
        }
    }
}
