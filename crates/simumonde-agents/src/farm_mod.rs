//! Single-active declarative farm modifiers; no executable extension loader.
//! External adapters supply an ordered field list and must not silently drop
//! unknown, duplicate, or unsupported values. JSON and HTTP are not provided.

#[path = "farm_mod_file.rs"]
mod file;
pub use file::FarmModFileError;

use crate::MAX_AGENTS;
use crate::work::{FarmProduction, WorkError};

#[derive(Debug, Clone, Copy)]
pub enum FieldValue<'a> {
    Number(f64),
    Text(&'a str),
    Fields(&'a [ManifestField<'a>]),
    Unsupported,
}

pub type ManifestField<'a> = (&'a str, FieldValue<'a>);

#[derive(Debug, Clone, PartialEq)]
pub struct FarmModManifest {
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: String,
    pub yield_multiplier: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FarmModError {
    UnknownField,
    DuplicateField,
    Manifest,
    Identity,
    Yield,
    ActiveConflict,
    Population,
    Production(WorkError),
}

/// Normalize a declarative API-1 interface before it can change any state.
/// Only farm_yield_multiplier is supported in the economy section.
pub fn normalize(fields: &[ManifestField<'_>]) -> Result<FarmModManifest, FarmModError> {
    use FarmModError::{DuplicateField, Identity, Manifest, UnknownField, Yield};
    let (mut api, mut id, mut version, mut name, mut description, mut economy) =
        (None, None, None, None, None, None);
    for &(key, value) in fields {
        let field = match key {
            "api" => &mut api,
            "id" => &mut id,
            "version" => &mut version,
            "name" => &mut name,
            "description" => &mut description,
            "economy" => &mut economy,
            _ => return Err(UnknownField),
        };
        if field.replace(value).is_some() {
            return Err(DuplicateField);
        }
    }

    if !matches!(api, Some(FieldValue::Number(number)) if number == 1.0) {
        return Err(Manifest);
    }
    let Some(FieldValue::Text(name)) = name else {
        return Err(Manifest);
    };
    if name.trim_matches(reference_whitespace).is_empty() || !text_fits(name, 64) {
        return Err(Manifest);
    }
    let (id, version) = match (id, version) {
        (None, None) => ("legacy.inline", "0.0.0"),
        (Some(FieldValue::Text(id)), Some(FieldValue::Text(version)))
            if valid_id(id) && valid_version(version) =>
        {
            (id, version)
        }
        _ => return Err(Identity),
    };
    let description = match description {
        None => "",
        Some(FieldValue::Text(description)) if text_fits(description, 512) => description,
        _ => return Err(Manifest),
    };
    let Some(FieldValue::Fields(economy)) = economy else {
        return Err(Yield);
    };
    let mut yield_multiplier = None;
    for &(key, value) in economy {
        if key != "farm_yield_multiplier" {
            return Err(UnknownField);
        }
        if yield_multiplier.replace(value).is_some() {
            return Err(DuplicateField);
        }
    }
    let Some(FieldValue::Number(yield_multiplier)) = yield_multiplier else {
        return Err(Yield);
    };
    if !(0.5..=2.0).contains(&yield_multiplier) {
        return Err(Yield);
    }
    Ok(FarmModManifest {
        id: id.into(),
        version: version.into(),
        name: name.into(),
        description: description.into(),
        yield_multiplier,
    })
}

fn text_fits(text: &str, limit: usize) -> bool {
    text.encode_utf16().take(limit + 1).count() <= limit
}

fn reference_whitespace(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

fn valid_id(id: &str) -> bool {
    if id.len() > 96 || !id.as_bytes().first().is_some_and(u8::is_ascii_lowercase) {
        return false;
    }
    let mut need_alphanumeric = false;
    for byte in id.bytes() {
        if byte.is_ascii_lowercase() || byte.is_ascii_digit() {
            need_alphanumeric = false;
        } else if matches!(byte, b'.' | b'_' | b'-') && !need_alphanumeric {
            need_alphanumeric = true;
        } else {
            return false;
        }
    }
    !need_alphanumeric
}

fn valid_version(version: &str) -> bool {
    if version.len() > 32 {
        return false;
    }
    let mut parts = version.split('.');
    (0..3).all(|_| {
        parts.next().is_some_and(|part| {
            !part.is_empty()
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|byte| byte.is_ascii_digit())
        })
    }) && parts.next().is_none()
}

#[derive(Debug, Default)]
pub struct FarmModState {
    active: Option<FarmModManifest>,
}

impl FarmModState {
    /// An independent snapshot; edits to it cannot alter the active modifier.
    pub fn active(&self) -> Option<FarmModManifest> {
        self.active.clone()
    }

    /// The reference's single-active policy: exact normalized repetition is
    /// a no-op, every other active replacement is rejected without mutation.
    pub fn activate(&mut self, fields: &[ManifestField<'_>]) -> Result<bool, FarmModError> {
        let manifest = normalize(fields)?;
        if let Some(active) = &self.active {
            return if *active == manifest {
                Ok(false)
            } else {
                Err(FarmModError::ActiveConflict)
            };
        }
        self.active = Some(manifest);
        Ok(true)
    }

    /// Apply the modifier to one real native periodic production call. The
    /// historical farmer estimate is floor(population / 3.5). No worker is
    /// reassigned: worker/World activation events remain outside this slice.
    pub fn produce_period(
        &self,
        farm: &mut FarmProduction,
        population: usize,
        open: bool,
    ) -> Result<u64, FarmModError> {
        if !(1..=MAX_AGENTS).contains(&population) {
            return Err(FarmModError::Population);
        }
        let farmers = (population * 2 / 7) as u32;
        let multiplier = self
            .active
            .as_ref()
            .map_or(1.0, |manifest| manifest.yield_multiplier);
        farm.periodic(farmers, multiplier, open)
            .map_err(FarmModError::Production)
    }
}
