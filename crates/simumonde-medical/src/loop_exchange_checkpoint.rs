//! Exact fixed-size V1 record for the fictional loop and exchange assembly.
//!
//! Layout: eight magic/version bytes (`SMLOXV01`), then six little-endian
//! u64 words: elapsed ms, two liquid amount IEEE-754 bit patterns, the
//! independent authoritative total bit pattern, and two tracer inventories.
//! The liquid sum is checked to within one representable step without
//! replacing the stored total. Held inputs and the transfer law are not
//! captured. No authenticity, file persistence, or physical validation claim
//! is made; consumers can compare against a known reproduced prefix.

use crate::{
    closed_hydraulic_loop::{ClosedLoop, ClosedLoopError},
    exchange_contract::{ExchangeStores, Nanomoles},
    loop_exchange_assembly::LoopExchangeAssembly,
    units::ElapsedMs,
};

const MAGIC: &[u8; 8] = b"SMLOXV01";
pub const LOOP_EXCHANGE_CHECKPOINT_LEN: usize = MAGIC.len() + 6 * 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoopExchangeCheckpointError {
    Length,
    MagicOrVersion,
    Liquid(ClosedLoopError),
}

impl LoopExchangeAssembly {
    #[must_use]
    pub fn encode_checkpoint(&self) -> [u8; LOOP_EXCHANGE_CHECKPOINT_LEN] {
        let (liquid, tracers, elapsed) = self.checkpoint_parts();
        let ([a, b], total) = liquid.checkpoint_parts();
        let words = [
            elapsed.as_millis(),
            a.to_bits(),
            b.to_bits(),
            total.to_bits(),
            tracers.air().get(),
            tracers.fluid().get(),
        ];
        let mut bytes = [0; LOOP_EXCHANGE_CHECKPOINT_LEN];
        bytes[..MAGIC.len()].copy_from_slice(MAGIC);
        for (out, word) in bytes[MAGIC.len()..].chunks_exact_mut(8).zip(words) {
            out.copy_from_slice(&word.to_le_bytes());
        }
        bytes
    }

    pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, LoopExchangeCheckpointError> {
        use LoopExchangeCheckpointError as Error;

        if bytes.len() != LOOP_EXCHANGE_CHECKPOINT_LEN {
            return Err(Error::Length);
        }
        let (magic, fields) = bytes.split_first_chunk::<8>().ok_or(Error::Length)?;
        if magic != MAGIC {
            return Err(Error::MagicOrVersion);
        }
        let mut words = [0; 6];
        for (word, field) in words.iter_mut().zip(fields.chunks_exact(8)) {
            let raw = <[u8; 8]>::try_from(field).map_err(|_| Error::Length)?;
            *word = u64::from_le_bytes(raw);
        }
        let [elapsed, a, b, total, air, fluid] = words;
        let liquid = ClosedLoop::from_checkpoint_parts(
            [f64::from_bits(a), f64::from_bits(b)],
            f64::from_bits(total),
        )
        .map_err(Error::Liquid)?;
        Ok(Self::from_checkpoint_parts(
            liquid,
            ExchangeStores::new(Nanomoles::new(air), Nanomoles::new(fluid)),
            ElapsedMs::from_millis(elapsed),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        closed_hydraulic_loop::MAX_TOTAL_AMOUNT, loop_exchange_assembly::HeldLoopExchange,
        passive_transfer::PassiveTransferLaw, units::StepMs,
    };
    use core::f64::consts::LN_2;

    fn start(amounts: [f64; 2]) -> LoopExchangeAssembly {
        LoopExchangeAssembly::new(
            ClosedLoop::new(amounts).unwrap(),
            ExchangeStores::new(Nanomoles::new(50), Nanomoles::new(50)),
        )
    }

    fn replace_word(bytes: &mut [u8; LOOP_EXCHANGE_CHECKPOINT_LEN], index: usize, value: u64) {
        let start = MAGIC.len() + index * 8;
        bytes[start..start + 8].copy_from_slice(&value.to_le_bytes());
    }

    #[test]
    fn exact_roundtrip_and_same_real_next_transfer_after_reopen() {
        let mut live = start([0.0, 2.0]);
        let input = HeldLoopExchange {
            duration: StepMs::from_millis(1000).unwrap(),
            drive_per_s: LN_2,
            return_per_s: 0.0,
            air_volume_l: 1.0,
            baseline_drive_volume_l: 1.0,
            liters_per_unit: 1.0,
        };
        let law = PassiveTransferLaw::from_conductance(1.0).unwrap();
        let first = live.advance(input, law).unwrap();
        assert_eq!(first.transfer.amount.get(), 12);
        let saved = live.encode_checkpoint();
        assert_eq!(&saved[..8], MAGIC);
        assert_eq!(&saved[8..16], &1000_u64.to_le_bytes());
        let mut loaded = LoopExchangeAssembly::decode_checkpoint(&saved).unwrap();
        assert_eq!(loaded.encode_checkpoint(), saved);
        let second = HeldLoopExchange {
            drive_per_s: 0.0,
            return_per_s: LN_2,
            ..input
        };
        let resumed = loaded.advance(second, law).unwrap();
        assert_eq!(resumed, live.advance(second, law).unwrap());
        assert_eq!(resumed.transfer.amount.get(), 1);
        assert_eq!(loaded.encode_checkpoint(), live.encode_checkpoint());
        assert_eq!(loaded.elapsed_ms(), 2000);
        assert_eq!(loaded.tracer_stores().total_nanomoles(), 100);
    }

    #[test]
    fn permits_one_ulp_difference_and_retains_authoritative_bits_and_wide_inventories() {
        let mut saved = start([0.25, 0.25]).encode_checkpoint();
        let total = 0.5_f64.to_bits();
        for word in [total - 1, total + 1] {
            replace_word(&mut saved, 3, word);
            replace_word(&mut saved, 4, u64::MAX);
            replace_word(&mut saved, 5, u64::MAX - 1);
            let restored = LoopExchangeAssembly::decode_checkpoint(&saved).unwrap();
            assert_eq!(restored.liquid_amounts(), [0.25, 0.25]);
            assert_eq!(restored.encode_checkpoint(), saved);
        }
        let zeros = start([-0.0, -0.0]).encode_checkpoint();
        let restored = LoopExchangeAssembly::decode_checkpoint(&zeros).unwrap();
        assert_eq!(
            restored.liquid_amounts().map(f64::to_bits),
            [(-0.0_f64).to_bits(); 2]
        );
        assert_eq!(restored.encode_checkpoint(), zeros);
    }

    #[test]
    fn rejects_length_version_and_unphysical_bits_or_implausible_total() {
        use LoopExchangeCheckpointError as Error;
        let saved = start([0.25, 0.25]).encode_checkpoint();
        for end in 0..saved.len() {
            assert_eq!(
                LoopExchangeAssembly::decode_checkpoint(&saved[..end]),
                Err(Error::Length)
            );
        }
        let mut trailing = saved.to_vec();
        trailing.push(0);
        assert_eq!(
            LoopExchangeAssembly::decode_checkpoint(&trailing),
            Err(Error::Length)
        );
        let mut changed = saved;
        changed[MAGIC.len() - 1] = b'2';
        assert_eq!(
            LoopExchangeAssembly::decode_checkpoint(&changed),
            Err(Error::MagicOrVersion)
        );
        for (index, word, error) in [
            (
                1,
                f64::NAN.to_bits(),
                ClosedLoopError::InvalidAmount { index: 0 },
            ),
            (
                2,
                (-0.25_f64).to_bits(),
                ClosedLoopError::InvalidAmount { index: 1 },
            ),
            (3, f64::INFINITY.to_bits(), ClosedLoopError::InvalidTotal),
            (
                3,
                (MAX_TOTAL_AMOUNT + 1.0).to_bits(),
                ClosedLoopError::InvalidTotal,
            ),
            (3, 0.5_f64.to_bits() + 2, ClosedLoopError::InvalidTotal),
            (3, 0.5_f64.to_bits() - 2, ClosedLoopError::InvalidTotal),
        ] {
            let mut corrupted = saved;
            replace_word(&mut corrupted, index, word);
            assert_eq!(
                LoopExchangeAssembly::decode_checkpoint(&corrupted),
                Err(Error::Liquid(error))
            );
        }
    }
}
