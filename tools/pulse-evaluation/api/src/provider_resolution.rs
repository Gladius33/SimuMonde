//! Resolve only declared compatibility. This cannot inspect, load or run
//! a native package, infer a clinical use, or prefer one compatible provider.
use crate::{
    BioGears820, ProviderCapabilities, Pulse440,
    request::{RequestError, ScenarioDocument, lower_experiment},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeclaredProvider {
    Pulse,
    BioGears,
}

impl DeclaredProvider {
    pub const KNOWN: [Self; 2] = [Self::Pulse, Self::BioGears];

    pub fn from_id(id: &str) -> Option<Self> {
        Self::KNOWN
            .into_iter()
            .find(|candidate| candidate.id() == id)
    }

    pub fn id(self) -> &'static str {
        self.capabilities().provider
    }

    fn capabilities(self) -> &'static ProviderCapabilities {
        match self {
            Self::Pulse => Pulse440::declared_capabilities(),
            Self::BioGears => BioGears820::declared_capabilities(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CompatibleProvider {
    pub provider: DeclaredProvider,
    pub operation: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResolutionKind {
    NoMatch,
    Unique(CompatibleProvider),
    Ambiguous,
}

#[derive(Debug)]
pub struct ProviderResolution {
    compatible: Vec<CompatibleProvider>,
}

#[derive(Debug)]
pub enum ResolutionError {
    EmptyCatalog,
    DuplicateProvider,
    Request(RequestError),
}

impl ProviderResolution {
    pub fn using_catalog(
        catalog: &[DeclaredProvider],
        bytes: &[u8],
    ) -> Result<Self, ResolutionError> {
        if catalog.is_empty() {
            return Err(ResolutionError::EmptyCatalog);
        }
        let mut present = [false; 2];
        for &provider in catalog {
            let slot = &mut present[usize::from(provider == DeclaredProvider::BioGears)];
            if *slot {
                return Err(ResolutionError::DuplicateProvider);
            }
            *slot = true;
        }
        let input = lower_experiment(bytes).map_err(ResolutionError::Request)?;
        let document = ScenarioDocument::parse(&input)
            .map_err(|error| ResolutionError::Request(RequestError::Format(error)))?;
        // A quiet-grid caller must choose the optional native driver explicitly.
        if matches!(document, ScenarioDocument::QuietRespiratoryGrid(_)) {
            return Err(ResolutionError::Request(
                RequestError::ExplicitProviderRequired,
            ));
        }
        let mut compatible = Vec::new();
        for (provider, present) in DeclaredProvider::KNOWN.into_iter().zip(present) {
            if !present {
                continue;
            }
            match document.preflight(provider.capabilities()) {
                Ok(operation) => compatible.push(CompatibleProvider {
                    provider,
                    operation,
                }),
                Err(
                    RequestError::Unsupported(_)
                    | RequestError::Comparison(_)
                    | RequestError::Witness(_),
                ) => {}
                Err(error) => return Err(ResolutionError::Request(error)),
            }
        }
        Ok(Self { compatible })
    }

    pub fn compatible(&self) -> &[CompatibleProvider] {
        &self.compatible
    }

    pub fn kind(&self) -> ResolutionKind {
        match self.compatible.as_slice() {
            [] => ResolutionKind::NoMatch,
            [only] => ResolutionKind::Unique(*only),
            _ => ResolutionKind::Ambiguous,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SHARED: &[u8] =
        b"simumonde-synthetic-scenario-v1\nprofile\tmale\t35\t1.78\t75\nrequest\tnone\t0\t2000\n";
    const PULSE_ONLY: &[u8] = b"simumonde-synthetic-airway-transition-v1\nprofile\tfemale\t41\t1.66\t62\nevent\tpulse-airway-obstruction-v1\t1020\t0.2\nsample\t0\nsample\t1020\nsample\t2200\n";

    #[test]
    fn declaration_only_distinguishes_unique_ambiguous_and_empty_matches() {
        let catalog = [DeclaredProvider::BioGears, DeclaredProvider::Pulse];
        let shared = ProviderResolution::using_catalog(&catalog, SHARED).unwrap();
        assert_eq!(shared.kind(), ResolutionKind::Ambiguous);
        assert_eq!(shared.compatible()[0].provider, DeclaredProvider::Pulse);
        assert_eq!(shared.compatible()[1].provider, DeclaredProvider::BioGears);
        let one = ProviderResolution::using_catalog(&catalog, PULSE_ONLY).unwrap();
        assert_eq!(
            one.kind(),
            ResolutionKind::Unique(CompatibleProvider {
                provider: DeclaredProvider::Pulse,
                operation: "airway-transition"
            })
        );
        let none = ProviderResolution::using_catalog(&catalog[..1], PULSE_ONLY).unwrap();
        assert_eq!(none.kind(), ResolutionKind::NoMatch);
    }

    #[test]
    fn malformed_document_is_never_an_empty_match_and_duplicate_declaration_is_refused() {
        assert!(matches!(
            ProviderResolution::using_catalog(&DeclaredProvider::KNOWN, b"not-a-document\n"),
            Err(ResolutionError::Request(RequestError::Format(_)))
        ));
        assert!(matches!(
            ProviderResolution::using_catalog(&[DeclaredProvider::Pulse; 2], SHARED),
            Err(ResolutionError::DuplicateProvider)
        ));
        assert!(matches!(
            ProviderResolution::using_catalog(&[], SHARED),
            Err(ResolutionError::EmptyCatalog)
        ));
        assert_eq!(DeclaredProvider::from_id("user-file"), None);
    }
}
