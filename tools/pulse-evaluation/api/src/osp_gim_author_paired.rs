//! Closed authored virtual GIM numerical reference. Never a patient or treatment API.
pub const ENGINE: &str = "osp-gim-author-paired-12.4.5";
pub const SCOPE: &str = "fixed-authored-virtual-paired-numerical-reference-only";
pub const SCHEMA: &str = "simumonde-gim-author-paired-request-v1";
pub const REQUEST: &[u8] =
    b"simumonde-gim-author-paired-request-v1\nreference\tcase-4\ncontrast\tmatched-no-input\n";

pub const PROOF: &str = concat!(
    "simumonde-gim-author-paired-proof-v1\n",
    "private-receipt-sha256\taf4b32922dca18e573008b05329fa2d1c9de8303a38a0dd35b9532b16273c0f8\n",
    "grids\t1001\t351\tminute\n",
    "matched-origin\tglucose\tinsulin\n",
    "complete\tvirtual-numerical-reference-only\tno-clinical-inference\n",
);

pub fn accepts(raw: &[u8]) -> bool {
    raw == REQUEST
}

pub fn verify(raw: &[u8]) -> bool {
    raw == PROOF.as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authored_pair_proof_requires_the_exact_native_receipt_and_scope() {
        assert!(accepts(REQUEST) && verify(PROOF.as_bytes()));
        let mut changed = PROOF.as_bytes().to_vec();
        let loc = PROOF.find("af4b").unwrap();
        changed[loc] = b'b';
        assert!(!verify(&changed));
        assert!(!verify(format!("{PROOF}patient\tunknown\n").as_bytes()));
    }
}
