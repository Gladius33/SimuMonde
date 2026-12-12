//! Legacy distance-based simulation cadence, independent of domain state.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lod {
    Near,
    Medium,
    Distant,
}

impl Lod {
    /// Distances are in legacy world units; invalid input is rejected.
    pub fn from_distance_squared(distance: f64) -> Option<Self> {
        if !distance.is_finite() || distance < 0.0 {
            return None;
        }
        Some(if distance < 260.0 * 260.0 {
            Self::Near
        } else if distance < 800.0 * 800.0 {
            Self::Medium
        } else {
            Self::Distant
        })
    }

    pub const fn period(self) -> u64 {
        match self {
            Self::Near => 1,
            Self::Medium => 5,
            Self::Distant => 50,
        }
    }

    /// Next *future* eligible tick at this cadence. The caller must recalculate
    /// the schedule when distance or slot assignment changes.
    pub const fn next_due_after(self, tick: u64, slot: u64) -> Option<u64> {
        let period = self.period();
        let delta = (slot % period + period - tick % period) % period;
        tick.checked_add(if delta == 0 { period } else { delta })
    }

    /// The reference uses the zero-based slot, not the public one-based ID.
    pub const fn is_due(self, tick: u64, slot: u64) -> bool {
        tick % self.period() == slot % self.period()
    }
}

#[cfg(test)]
mod tests {
    use super::Lod;

    #[test]
    fn next_resident_due_tick_matches_the_scheduler_at_every_phase() {
        for lod in [Lod::Near, Lod::Medium, Lod::Distant] {
            for slot in 0..103 {
                for tick in 0..102 {
                    let due = lod.next_due_after(tick, slot).unwrap();
                    assert!(due > tick && due - tick <= lod.period());
                    assert!(lod.is_due(due, slot));
                    assert!(!(tick + 1..due).any(|earlier| lod.is_due(earlier, slot)));
                }
            }
        }
        assert_eq!(Lod::Near.next_due_after(u64::MAX - 1, 0), Some(u64::MAX));
        assert_eq!(Lod::Near.next_due_after(u64::MAX, 0), None);
        assert_eq!(Lod::Distant.next_due_after(u64::MAX, 0), None);
    }
}
