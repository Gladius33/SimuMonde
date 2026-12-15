//! Persisted immutable geometry and explicit bindings to neutral admission slots.
use crate::admission::venue::map::clocked::{ClockedAdmissionMap, ClockedAdmissionStatus};
use crate::admission::venue::map::{AdmissionMap, MAX_ADMISSION_PLACES, PlaceCatalogueEntry};
use simumonde_core::command_checkpoint::{CommandSession, STATE_LIMIT, read_published_v2};
use simumonde_core::{
    command_transaction::CommandOutcome,
    extension_checkpoint::{ClockedExtensionReceipt, ClockedSectionEditReceipt},
};
use std::fmt::Write as _;
use std::path::Path;

pub const MAX_REGISTRY_BYTES: usize = 16_384;
const MAX_PLACES: usize = 128;
const MAX_DIMENSION: u32 = 1_000_000;
const HEADER: &str = "SM-NEUTRAL-PLACE-REGISTRY-V1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Place {
    pub id: String,
    pub kind: String,
    pub geometry: [u32; 4],
    /// For an unmetered location this is None, not a closed admission slot.
    pub admission: Option<(usize, u32)>,
}

/// Read-only registry projection of exactly one committed clock frontier.
pub struct ClockedPlaceCatalogue<'a> {
    pub revision: u64,
    pub ticks: u64,
    pub rows: Vec<(&'a Place, Option<u32>)>,
}

impl ClockedPlaceCatalogue<'_> {
    /// Neutral machine-readable projection. Private queue and receipt data
    /// are never serialized. Names are validated before constructing JSON.
    pub fn to_json(&self) -> Result<String, &'static str> {
        if self.rows.len() > MAX_PLACES
            || self
                .rows
                .iter()
                .any(|(place, _)| !identifier(&place.id) || !identifier(&place.kind))
        {
            return Err("invalid JSON catalogue identity");
        }
        let mut out = format!(
            "{{\"schema\":\"simumonde-neutral-clocked-place-catalogue-json-v1\",\"revision\":{},\"ticks\":{},\"places\":[",
            self.revision, self.ticks
        );
        for (index, (place, capacity)) in self.rows.iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            let [x, y, w, h] = place.geometry;
            let capacity = capacity.map_or_else(|| "null".into(), |limit| limit.to_string());
            let _ = write!(
                out,
                "{{\"id\":\"{}\",\"kind\":\"{}\",\"x\":{x},\"y\":{y},\"w\":{w},\"h\":{h},\"capacity\":{capacity}}}",
                place.id, place.kind
            );
        }
        out.push_str("]}\n");
        Ok(out)
    }
}

pub struct PlaceRegistry {
    bounds: [u32; 2],
    places: Vec<Place>,
}

const BUNDLE_HEADER: &[u8; 8] = b"SMREGCT1";

/// A preview of the same bundle transition that a fork would publish.
pub struct BundleAdvancePreview {
    pub source_revision: u64,
    pub resulting_catalogue: String,
    pub outcome: CommandOutcome<ClockedExtensionReceipt>,
}

/// One immutable publication holding the exact committed clock and its checked registry.
pub struct ClockedRegistryBundle {
    registry: PlaceRegistry,
    clock: Vec<u8>,
    status: ClockedAdmissionStatus,
}

impl ClockedRegistryBundle {
    pub fn capture(registry: PlaceRegistry, clock: &Path, revision: u64) -> Result<Self, String> {
        let (bytes, _) = read_published_v2(clock).map_err(|error| format!("{error:?}"))?;
        let bundle = Self::validated(registry, bytes)?;
        if bundle.status.revision != revision {
            return Err("clocked bundle revision does not match expected revision".into());
        }
        Ok(bundle)
    }

    fn validated(registry: PlaceRegistry, clock: Vec<u8>) -> Result<Self, String> {
        let status =
            ClockedAdmissionMap::inspect_snapshot(&clock).map_err(|error| format!("{error:?}"))?;
        registry.bind(&status.map)?;
        Ok(Self {
            registry,
            clock,
            status,
        })
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let (_, image) = read_published_v2(path).map_err(|error| format!("{error:?}"))?;
        if !image.receipts.is_empty() || !image.state.starts_with(BUNDLE_HEADER) {
            return Err("invalid immutable clocked registry bundle".into());
        }
        let count = image
            .state
            .get(8..12)
            .ok_or("missing registry bundle length")?;
        let length =
            u32::from_le_bytes(count.try_into().map_err(|_| "invalid registry length")?) as usize;
        if !(1..=MAX_REGISTRY_BYTES).contains(&length) || length >= image.state.len() - 12 {
            return Err("invalid registry bundle members".into());
        }
        let registry = PlaceRegistry::parse(&image.state[12..12 + length])?;
        Self::validated(registry, image.state[12 + length..].to_vec())
    }

    pub fn publish(&self, destination: &Path) -> Result<(), String> {
        let registry = self.registry.to_bytes();
        let size = 12 + registry.len() + self.clock.len();
        if size > STATE_LIMIT {
            return Err("clocked registry bundle exceeds publication limit".into());
        }
        let mut bytes = Vec::with_capacity(size);
        bytes.extend_from_slice(BUNDLE_HEADER);
        bytes.extend_from_slice(&(registry.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&registry);
        bytes.extend_from_slice(&self.clock);
        CommandSession::create_published(destination, bytes)
            .map(|_| ())
            .map_err(|error| format!("{error:?}"))
    }

    pub fn catalogue(&self) -> Result<ClockedPlaceCatalogue<'_>, &'static str> {
        self.registry.clocked_catalogue(&self.status)
    }

    /// Compute one prospective transition without reserving the key or
    /// writing a destination. Preview and fork use the same checked owner.
    pub fn preview_advance(
        &self,
        key: &str,
        expected_revision: u64,
        elapsed_ms: u32,
        paused: bool,
    ) -> Result<BundleAdvancePreview, String> {
        let successor = ClockedAdmissionMap::derive_snapshot(
            &self.clock,
            key,
            expected_revision,
            elapsed_ms,
            paused,
        )
        .map_err(|error| format!("{error:?}"))?;
        let status = ClockedAdmissionMap::inspect_snapshot(&successor.bytes)
            .map_err(|error| format!("{error:?}"))?;
        let catalogue = self
            .registry
            .clocked_catalogue(&status)
            .map_err(str::to_owned)?
            .to_json()
            .map_err(str::to_owned)?;
        Ok(BundleAdvancePreview {
            source_revision: self.status.revision,
            resulting_catalogue: catalogue,
            outcome: successor.outcome,
        })
    }

    /// Advance the immutable bundle into a new one, carrying the named
    /// registry, clocked queues and ordered receipts in a single publication.
    /// No source is overwritten; a retained-key replay produces no new file.
    pub fn fork_advance(
        self,
        destination: &Path,
        key: &str,
        expected_revision: u64,
        elapsed_ms: u32,
        paused: bool,
    ) -> Result<CommandOutcome<ClockedExtensionReceipt>, String> {
        let successor = ClockedAdmissionMap::derive_snapshot(
            &self.clock,
            key,
            expected_revision,
            elapsed_ms,
            paused,
        )
        .map_err(|error| format!("{error:?}"))?;
        if matches!(&successor.outcome, CommandOutcome::Applied(_)) {
            Self::validated(self.registry, successor.bytes)?.publish(destination)?;
        }
        Ok(successor.outcome)
    }

    /// Publish an immutable fork with a named site's changed capacity and
    /// the exact edit receipt. Never advances the clock. A retained replay
    /// never creates a new file, and no existing destination is replaced.
    pub fn fork_named_limit(
        self,
        destination: &Path,
        key: &str,
        expected_revision: u64,
        place_id: &str,
        limit: u32,
    ) -> Result<CommandOutcome<ClockedSectionEditReceipt>, String> {
        let slot = self
            .registry
            .places
            .iter()
            .find(|row| row.id == place_id)
            .and_then(|row| row.admission.map(|(slot, _)| slot))
            .and_then(|slot| u32::try_from(slot).ok())
            .ok_or("unknown or unmetered admission place")?;
        let successor = ClockedAdmissionMap::derive_limit_snapshot(
            &self.clock,
            key,
            expected_revision,
            slot,
            limit,
        )
        .map_err(|error| format!("{error:?}"))?;
        if let CommandOutcome::Applied(receipt) = &successor.outcome {
            let derived = Self::validated(self.registry, successor.bytes)?;
            if derived.status.ticks != self.status.ticks
                || receipt.clock_ticks != self.status.ticks
                || derived.status.revision != receipt.revision
            {
                return Err("named admission limit moved the clock".into());
            }
            derived.publish(destination)?;
        }
        Ok(successor.outcome)
    }

    /// Restore the exact nested clock, including retained receipts, into a new path only.
    pub fn restore_clock(&self, destination: &Path) -> Result<(), String> {
        CommandSession::create_from_v2(destination, &self.clock)
            .map(|_| ())
            .map_err(|error| format!("{error:?}"))
    }
}

fn uint(value: &str) -> Option<u32> {
    if value.is_empty()
        || value.len() > 10
        || !value.bytes().all(|c| c.is_ascii_digit())
        || (value.len() > 1 && value.starts_with('0'))
    {
        return None;
    }
    value.parse().ok()
}

pub fn identifier(value: &str) -> bool {
    let v = value.as_bytes();
    !v.is_empty()
        && v.len() <= 32
        && v[0].is_ascii_lowercase()
        && v.last().is_some_and(|x| *x != b'-')
        && !value.contains("--")
        && v.iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

impl PlaceRegistry {
    /// Build a registry from typed, domain-owned declarations. The resulting
    /// order is canonical regardless of the declaration order.
    pub fn from_places(bounds: [u32; 2], mut places: Vec<Place>) -> Result<Self, &'static str> {
        if places.is_empty()
            || places.len() > MAX_PLACES
            || places
                .iter()
                .any(|place| !identifier(&place.id) || !identifier(&place.kind))
        {
            return Err("invalid typed place declarations");
        }
        places.sort_unstable_by(|a, b| a.id.cmp(&b.id));
        // Use the same geometry, slot and exact framing checks as persistence.
        Self::parse(&Self { bounds, places }.to_bytes())
    }

    pub fn parse(raw: &[u8]) -> Result<Self, &'static str> {
        if raw.len() > MAX_REGISTRY_BYTES
            || !raw.is_ascii()
            || !raw.ends_with(b"\n")
            || raw.contains(&b'\r')
        {
            return Err("invalid bounded registry framing");
        }
        let text = std::str::from_utf8(raw).map_err(|_| "invalid registry encoding")?;
        let mut lines = text[..text.len() - 1].split('\n');
        if lines.next() != Some(HEADER) {
            return Err("unrecognized registry version");
        }
        let bound = lines.next().ok_or("missing registry bounds")?;
        let mut fields = bound.split('\t');
        let (Some("bounds"), Some(w), Some(h), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err("invalid registry bounds");
        };
        let dim = |v| uint(v).filter(|n| (1..=MAX_DIMENSION).contains(n));
        let bounds = [
            dim(w).ok_or("invalid bounds width")?,
            dim(h).ok_or("invalid bounds height")?,
        ];
        let mut places: Vec<Place> = Vec::new();
        let mut used = [false; MAX_ADMISSION_PLACES];
        for line in lines {
            let f: Vec<_> = line.split('\t').collect();
            let ["place", id, kind, x, y, w, h, binding @ ..] = f.as_slice() else {
                return Err("invalid registry row");
            };
            if places.len() == MAX_PLACES
                || !identifier(id)
                || !identifier(kind)
                || places.last().is_some_and(|old| old.id.as_str() >= *id)
            {
                return Err("invalid, duplicate or unordered place identity");
            }
            let [x, y, w, h] = [x, y, w, h].map(|v| uint(v).unwrap_or(u32::MAX));
            if x >= bounds[0]
                || y >= bounds[1]
                || w == 0
                || h == 0
                || w > bounds[0] - x
                || h > bounds[1] - y
            {
                return Err("place rectangle leaves registry bounds");
            }
            let admission = match binding {
                ["unmetered"] => None,
                ["metered", slot, limit] => {
                    let slot = uint(slot)
                        .filter(|&n| (n as usize) < MAX_ADMISSION_PLACES)
                        .ok_or("invalid admission slot")? as usize;
                    if used[slot] {
                        return Err("duplicate admission slot binding");
                    }
                    used[slot] = true;
                    Some((slot, uint(limit).ok_or("invalid default admission limit")?))
                }
                _ => return Err("invalid optional admission binding"),
            };
            places.push(Place {
                id: (*id).into(),
                kind: (*kind).into(),
                geometry: [x, y, w, h],
                admission,
            });
        }
        if places.is_empty() {
            return Err("empty place registry");
        }
        Ok(Self { bounds, places })
    }

    /// Compose two validated fragments without allowing either provider to
    /// override an identity, slot, or world bounds from the other.
    pub fn compose(left: Self, right: Self) -> Result<Self, &'static str> {
        if left.bounds != right.bounds {
            return Err("provider place bounds differ");
        }
        let mut places = left.places;
        places.extend(right.places);
        Self::from_places(left.bounds, places)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = format!("{HEADER}\nbounds\t{}\t{}\n", self.bounds[0], self.bounds[1]);
        for place in &self.places {
            let [x, y, w, h] = place.geometry;
            let _ = write!(
                out,
                "place\t{}\t{}\t{x}\t{y}\t{w}\t{h}\t",
                place.id, place.kind
            );
            match place.admission {
                None => out.push_str("unmetered\n"),
                Some((slot, limit)) => {
                    let _ = writeln!(out, "metered\t{slot}\t{limit}");
                }
            }
        }
        out.into_bytes()
    }

    pub fn bind(&self, map: &AdmissionMap) -> Result<Vec<(&Place, Option<u32>)>, &'static str> {
        let slots: Vec<PlaceCatalogueEntry> = map.catalogue().collect();
        if self.places.iter().filter(|p| p.admission.is_some()).count() != slots.len() {
            return Err("registry does not cover every admitted place");
        }
        self.places
            .iter()
            .map(|p| match p.admission {
                None => Ok((p, None)),
                Some((slot, limit)) => {
                    let v = slots.get(slot).ok_or("missing registry admission slot")?;
                    let r = v.rectangle;
                    if v.default_limit != limit
                        || p.geometry.map(f64::from) != [r.x, r.y, r.width, r.height]
                    {
                        return Err("registry geometry or default admission limit differs");
                    }
                    Ok((p, Some(v.active_limit)))
                }
            })
            .collect()
    }

    /// Bind geometry and capacities before returning any row or clock metadata.
    pub fn clocked_catalogue(
        &self,
        status: &ClockedAdmissionStatus,
    ) -> Result<ClockedPlaceCatalogue<'_>, &'static str> {
        Ok(ClockedPlaceCatalogue {
            revision: status.revision,
            ticks: status.ticks,
            rows: self.bind(&status.map)?,
        })
    }

    /// Observe the caller's exact revision without advancing or replaying it.
    pub fn observe_clocked(
        &self,
        checkpoint: &Path,
        expected_revision: u64,
    ) -> Result<ClockedPlaceCatalogue<'_>, String> {
        let map = ClockedAdmissionMap::open(checkpoint).map_err(|error| format!("{error:?}"))?;
        let status = map.status().map_err(|error| format!("{error:?}"))?;
        if expected_revision != status.revision {
            return Err("clocked registry revision does not match expected revision".into());
        }
        self.clocked_catalogue(&status).map_err(str::to_owned)
    }

    pub fn publish(&self, destination: &Path) -> Result<(), String> {
        CommandSession::create_published(destination, self.to_bytes())
            .map(|_| ())
            .map_err(|err| format!("{err:?}"))
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let (_, image) = read_published_v2(path).map_err(|err| format!("{err:?}"))?;
        if !image.receipts.is_empty() {
            return Err("a frozen registry cannot contain command receipts".into());
        }
        Self::parse(&image.state).map_err(str::to_owned)
    }
}
