//! Closed source-model comparison. Never accepts individual or treatment data.
pub const SCHEMA: &str = "simumonde-gim-profile-event-request-v1";
pub const ENGINE: &str = "osp-gim-profile-event-reference-12.4.5";
pub const SCOPE: &str = "fixed-source-virtual-profile-event-numeric-contrast-only";
pub const WORKER_LIMIT: u64 = 1200;

pub const REQUEST: &str = concat!(
    "simumonde-gim-profile-event-request-v1\n",
    "profiles\tHealthy\tT1DM\n",
    "arms\tcontrol\tsource-event\n",
);
const PROOF: &str = concat!(
    "simumonde-gim-profile-event-proof-v1\n",
    "model\te78bb23d39ce7138f46bb876a54b43becb79bbf833e50c0cd7006f2a80eac3cb\n",
    "table\t305577c76510cc423135c09a81b79188bbf70d62b007b30b7a33df590e6f945e\n",
    "runtime\td74aad1b45c5431e8ef3165ce13bd5ea507a93ff0f7e92b995b4444cead3a51b\n",
    "grid\t301\t4\t3\tminute\n",
    "arm\tHealthy\tcontrol\t229e4a2b6c296e2f736f1b2c5b7be15efd9ea107e0ad9833539ea23e33303ff3\n",
    "arm\tHealthy\tevent\t3ecf20d825085f6aea2749bd9fbba9b5ebb38e9f8c47d44759dbf0a1168bda0a\n",
    "change\tHealthy\t300\t300\t300\n",
    "arm\tT1DM\tcontrol\t764589ddd29476b7c74d1683938151825668b86138664dcf86caf2b7f47dc775\n",
    "arm\tT1DM\tevent\tb31629ff93e30cc946e2f435007fb7d7ad5d8a5a93071b69a8c35f1c3853eb40\n",
    "change\tT1DM\t300\t300\t300\n",
    "contrast\t300\t300\t300\n",
    "complete\texact-fresh-repeat\twithin-profile\tno-clinical-inference\n",
);

pub fn accepts(request: &[u8]) -> bool {
    request == REQUEST.as_bytes()
}

pub fn verify(report: &[u8]) -> bool {
    report == PROOF.as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gim_profile_event_contract_requires_explicit_paired_virtual_references_and_four_exact_hashes()
     {
        assert!(accepts(REQUEST.as_bytes()));
        assert!(verify(PROOF.as_bytes()));
        for invalid in [
            REQUEST.replace("Healthy\tT1DM", "stock\tT1DM"),
            REQUEST.replace("source-event", "prescribed-intervention"),
            format!("{REQUEST}patient\tfictional\n"),
            REQUEST.replace('\n', "\r\n"),
        ] {
            assert!(!accepts(invalid.as_bytes()));
        }
        for invalid in [
            PROOF.replace("229e4a2b", "00000000"),
            PROOF.replace("T1DM\tevent", "Healthy\tevent"),
            PROOF.replace("contrast\t300\t300\t300", "contrast\t299\t300\t300"),
            PROOF.replace("no-clinical-inference", "clinical-inference"),
            format!("{PROOF}extra\n"),
        ] {
            assert!(!verify(invalid.as_bytes()));
        }
    }
}
