//! Stable topology identifiers for three abstract fictional stores.
//!
//! The graph specifies only the allowed directions and kind of each
//! boundary. It does not identify a physical location or imply a rate,
//! state, or unlisted connection.

/// A vertex in the synthetic model.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CompartmentId {
    AirStore,
    LiquidDriveStore,
    LiquidReturnStore,
}

/// Stable vertex order: air, liquid drive, liquid return.
pub const ALL_COMPARTMENTS: [CompartmentId; 3] = [
    CompartmentId::AirStore,
    CompartmentId::LiquidDriveStore,
    CompartmentId::LiquidReturnStore,
];

impl CompartmentId {
    /// Canonical, case-sensitive identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AirStore => "air-store",
            Self::LiquidDriveStore => "liquid-drive-store",
            Self::LiquidReturnStore => "liquid-return-store",
        }
    }

    /// Parse only an exact canonical identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        ALL_COMPARTMENTS
            .into_iter()
            .find(|&item| item.as_str() == id)
    }
}

/// Kind of directed relation between two synthetic stores.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum BoundaryKind {
    LiquidDrive,
    LiquidReturn,
    InertExchange,
}

impl BoundaryKind {
    /// Canonical, case-sensitive identifier of the relation kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LiquidDrive => "liquid-drive",
            Self::LiquidReturn => "liquid-return",
            Self::InertExchange => "inert-exchange",
        }
    }

    /// Parse only an exact canonical relation-kind identifier.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "liquid-drive" => Some(Self::LiquidDrive),
            "liquid-return" => Some(Self::LiquidReturn),
            "inert-exchange" => Some(Self::InertExchange),
            _ => None,
        }
    }
}

/// Directed relation from a source to a destination.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Boundary {
    pub from: CompartmentId,
    pub to: CompartmentId,
    pub kind: BoundaryKind,
}

use BoundaryKind::{InertExchange, LiquidDrive, LiquidReturn};
use CompartmentId::{AirStore, LiquidDriveStore, LiquidReturnStore};

/// Stable directed edge order: liquid drive, liquid return, exchange in
/// each direction. The only exchange neighbor of air is liquid drive.
pub const BOUNDARIES: [Boundary; 4] = [
    Boundary {
        from: LiquidReturnStore,
        to: LiquidDriveStore,
        kind: LiquidDrive,
    },
    Boundary {
        from: LiquidDriveStore,
        to: LiquidReturnStore,
        kind: LiquidReturn,
    },
    Boundary {
        from: AirStore,
        to: LiquidDriveStore,
        kind: InertExchange,
    },
    Boundary {
        from: LiquidDriveStore,
        to: AirStore,
        kind: InertExchange,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn canonical_labels_are_exact_and_round_trip() {
        assert_eq!(
            ALL_COMPARTMENTS.map(CompartmentId::as_str),
            ["air-store", "liquid-drive-store", "liquid-return-store"]
        );
        for compartment in ALL_COMPARTMENTS {
            assert_eq!(
                CompartmentId::from_id(compartment.as_str()),
                Some(compartment)
            );
        }
        let kinds = [LiquidDrive, LiquidReturn, InertExchange];
        assert_eq!(
            kinds.map(BoundaryKind::as_str),
            ["liquid-drive", "liquid-return", "inert-exchange"]
        );
        for kind in kinds {
            assert_eq!(BoundaryKind::from_id(kind.as_str()), Some(kind));
        }
        for unknown in ["", "Air-store", "air-store ", "air_store", "inert-exchange"] {
            assert_eq!(CompartmentId::from_id(unknown), None);
        }
        for unknown in [
            "",
            "Liquid-drive",
            "liquid-drive ",
            "liquid_drive",
            "air-store",
        ] {
            assert_eq!(BoundaryKind::from_id(unknown), None);
        }
    }

    #[test]
    fn exact_graph_has_no_parallel_self_or_unlisted_edges() {
        let edges = BOUNDARIES.map(|edge| (edge.from, edge.to, edge.kind));
        assert_eq!(
            edges,
            [
                (LiquidReturnStore, LiquidDriveStore, LiquidDrive),
                (LiquidDriveStore, LiquidReturnStore, LiquidReturn),
                (AirStore, LiquidDriveStore, InertExchange),
                (LiquidDriveStore, AirStore, InertExchange),
            ]
        );
        assert_eq!(HashSet::from(ALL_COMPARTMENTS).len(), 3);
        assert_eq!(HashSet::from(BOUNDARIES).len(), 4);
        for from in ALL_COMPARTMENTS {
            for to in ALL_COMPARTMENTS {
                let match_count = BOUNDARIES
                    .iter()
                    .filter(|edge| edge.from == from && edge.to == to)
                    .count();
                assert_eq!(
                    match_count,
                    usize::from(from != to && (from == LiquidDriveStore || to == LiquidDriveStore))
                );
            }
        }
    }
}
