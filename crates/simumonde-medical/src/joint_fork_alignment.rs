//! Model-agnostic temporal alignment is insufficient for a paired work
//! comparison: the verified checkpoint and unchanged mechanical input
//! semantics must match up to the exact fork. No interpolation is applied.
use crate::{
    authored_joint_passive::AuthoredJointPassive,
    authored_reciprocal_program::{AuthoredReciprocalPhase, AuthoredReciprocalProgram},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JointForkAlignmentError {
    Boundary,
    Shape,
    ChangedPrefix { phase: usize },
    ChangedGrid { phase: usize },
    InternalSourceInconsistency,
}

fn signature(phase: &AuthoredReciprocalPhase) -> [u64; 4] {
    [
        phase.duration.as_millis(),
        phase.held.airway.get().to_bits(),
        phase.held.muscle.get().to_bits(),
        phase.held.external_b.pascals().to_bits(),
    ]
}

/// Require matching configured sample times and bit-identical effective held
/// commands before the fork. The alternative may use different spelling for
/// the same numeric prefix; the saved *baseline* is bound to exact raw bytes
/// by the checkpoint verifier separately. Both schedules are already passive.
pub(crate) fn validate_alignment(
    baseline: &AuthoredJointPassive,
    alternate: &AuthoredJointPassive,
    count: usize,
) -> Result<(), JointForkAlignmentError> {
    use JointForkAlignmentError as E;
    if !(1..baseline.phases()).contains(&count) {
        return Err(E::Boundary);
    }
    if baseline.phases() != alternate.phases() {
        return Err(E::Shape);
    }
    let a = AuthoredReciprocalProgram::parse(baseline.source())
        .map_err(|_| E::InternalSourceInconsistency)?;
    let b = AuthoredReciprocalProgram::parse(alternate.source())
        .map_err(|_| E::InternalSourceInconsistency)?;
    for (i, (x, y)) in a.steps().iter().zip(b.steps()).enumerate() {
        if i < count && signature(x) != signature(y) {
            return Err(E::ChangedPrefix { phase: i + 1 });
        }
        if i >= count && x.duration != y.duration {
            return Err(E::ChangedGrid { phase: i + 1 });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authored_joint_passive::tests::SOURCE;

    fn changed(from: &str, into: &str) -> AuthoredJointPassive {
        AuthoredJointPassive::parse(
            String::from_utf8_lossy(SOURCE)
                .replace(from, into)
                .as_bytes(),
        )
        .unwrap()
    }

    #[test]
    fn exact_effective_prefix_and_grid_are_required_but_alternate_spelling_is_allowed() {
        let baseline = AuthoredJointPassive::parse(SOURCE).unwrap();
        let same_prefix = changed("1000\t1\t", "1000\t1e0\t");
        assert_eq!(validate_alignment(&baseline, &same_prefix, 1), Ok(()));
        assert_eq!(
            validate_alignment(&baseline, &changed("1000\t1\t", "1000\t0.8\t"), 1),
            Err(JointForkAlignmentError::ChangedPrefix { phase: 1 })
        );
        assert_eq!(
            validate_alignment(&baseline, &changed("500\t0.75\t", "501\t0.75\t"), 1),
            Err(JointForkAlignmentError::ChangedGrid { phase: 2 })
        );
        assert_eq!(
            validate_alignment(&baseline, &changed("500\t0.75\t", "500\t0.55\t"), 1),
            Ok(())
        );
    }
}
