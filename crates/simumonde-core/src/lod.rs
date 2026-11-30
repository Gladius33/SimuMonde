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

    /// The reference uses the zero-based slot, not the public one-based ID.
    pub const fn is_due(self, tick: u64, slot: u64) -> bool {
        tick % self.period() == slot % self.period()
    }
}
