//! Persisted immutable geometry and explicit bindings to neutral admission slots.
use crate::admission::venue::map::clocked::{ClockedAdmissionMap, ClockedAdmissionStatus};
use crate::admission::venue::map::{AdmissionMap, MAX_ADMISSION_PLACES, PlaceCatalogueEntry};
use simumonde_core::command_checkpoint::{CommandSession, read_published_v2};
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

pub struct PlaceRegistry {
    bounds: [u32; 2],
    places: Vec<Place>,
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
