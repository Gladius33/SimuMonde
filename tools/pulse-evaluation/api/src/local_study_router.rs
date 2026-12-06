//! Explicit, distinct fictional model selection. No model switching or blended state.
use crate::{
    BioGears820, Pulse440,
    experiment::SCHEMA as NEUTRAL_SCHEMA,
    osp_transport_reference,
    request::{ScenarioDocument, lower_experiment},
    tissue_assay,
};

pub const ROUTER_SCHEMA: &str = "simumonde-fictional-study-router-v1";
pub const MAX_DOCUMENT: usize = crate::scenario::MAX_SCENARIO_BYTES + 128;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    Pulse,
    BioGears,
    PhysiCell,
    OspTransport,
}

impl Engine {
    pub fn id(self) -> &'static str {
        match self {
            Self::Pulse => "pulse-4.4.0",
            Self::BioGears => "biogears-8.2.0",
            Self::PhysiCell => "physicell-1.14.2",
            Self::OspTransport => "osp-simmodel-native",
        }
    }

    pub fn scope(self) -> &'static str {
        match self {
            Self::Pulse | Self::BioGears => "fictional-provider-owned-physiology-only",
            Self::PhysiCell => "seed-sensitivity-only-not-treatment",
            Self::OspTransport => "anonymous-multicompartment-mathematics-only",
        }
    }

    pub fn operator_arguments(self) -> usize {
        match self {
            Self::Pulse | Self::BioGears => 2,
            Self::PhysiCell => 5,
            Self::OspTransport => 4,
        }
    }

    pub fn wire_model(self) -> &'static str {
        match self {
            Self::Pulse | Self::BioGears => NEUTRAL_SCHEMA,
            Self::PhysiCell => tissue_assay::SCHEMA,
            Self::OspTransport => "simumonde-osp-transport-reference-request-v1",
        }
    }
}

pub const ENGINES: [Engine; 4] = [
    Engine::Pulse,
    Engine::BioGears,
    Engine::PhysiCell,
    Engine::OspTransport,
];

#[derive(Debug)]
pub struct Routed<'a> {
    pub engine: Engine,
    pub payload: &'a [u8],
}

pub fn declared_catalog() -> String {
    use std::fmt::Write as _;
    let mut body = format!(
        "simumonde-fictional-study-router-catalog-v1\t{ROUTER_SCHEMA}\tdeclared-only\tno-model-executed\n"
    );
    for engine in ENGINES {
        writeln!(
            body,
            "engine\t{}\t{}\t{}\t{}",
            engine.id(),
            engine.wire_model(),
            engine.scope(),
            engine.operator_arguments()
        )
        .unwrap();
    }
    body.push_str("policy\texplicit-provider-only\tno-fallback\tno-input-or-state-coupling\n");
    body
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteError {
    InvalidEnvelope,
    UnsupportedEngine,
    InvalidPayload,
    UnsupportedPayload,
}

pub fn parse(raw: &[u8]) -> Result<Routed<'_>, RouteError> {
    use RouteError::*;
    if raw.len() > MAX_DOCUMENT || !raw.is_ascii() {
        return Err(InvalidEnvelope);
    }
    let text = std::str::from_utf8(raw).map_err(|_| InvalidEnvelope)?;
    let (meta, payload) = text.split_once("\n\n").ok_or(InvalidEnvelope)?;
    let mut fields = meta.split('\n');
    if fields.next() != Some(ROUTER_SCHEMA) {
        return Err(InvalidEnvelope);
    }
    let name = fields
        .next()
        .and_then(|line| line.strip_prefix("engine\t"))
        .ok_or(InvalidEnvelope)?;
    if fields.next().is_some() || !payload.ends_with('\n') {
        return Err(InvalidEnvelope);
    }
    let engine = ENGINES
        .into_iter()
        .find(|e| e.id() == name)
        .ok_or(UnsupportedEngine)?;
    if payload.split('\n').next() != Some(engine.wire_model()) {
        return Err(InvalidPayload);
    }
    let bytes = payload.as_bytes();
    match engine {
        Engine::Pulse | Engine::BioGears => {
            let lowered = lower_experiment(bytes).map_err(|_| InvalidPayload)?;
            let document = ScenarioDocument::parse(&lowered).map_err(|_| InvalidPayload)?;
            let caps = if engine == Engine::Pulse {
                Pulse440::declared_capabilities()
            } else {
                BioGears820::declared_capabilities()
            };
            document.preflight(caps).map_err(|_| UnsupportedPayload)?;
        }
        Engine::PhysiCell => {
            tissue_assay::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::OspTransport => {
            if !osp_transport_reference::accepts(bytes) {
                return Err(InvalidPayload);
            }
        }
    }
    Ok(Routed {
        engine,
        payload: bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_study_router_requires_a_single_explicit_provider_and_matching_input_family() {
        let payload = "simumonde-fictional-tissue-assay-v1\nseed-left\t17\nseed-right\t29\nhorizon-min\t120\n";
        let ready = format!("{ROUTER_SCHEMA}\nengine\tphysicell-1.14.2\n\n{payload}");
        let got = parse(ready.as_bytes()).unwrap();
        assert_eq!(got.engine, Engine::PhysiCell);
        assert_eq!(got.payload, payload.as_bytes());
        for malformed in [
            ready.replace("physicell-1.14.2", "pulse-4.4.0"),
            ready.replace("physicell-1.14.2", "osp-simmodel-native"),
            ready.replace("physicell-1.14.2", "auto"),
            ready.replace("seed-right", "treatment-dose"),
            ready.replace("\n\n", "\nengine\tpulse-4.4.0\n\n"),
            format!("{ready}extra\n"),
        ] {
            assert!(parse(malformed.as_bytes()).is_err());
        }
        let catalog = declared_catalog();
        assert_eq!(
            catalog
                .lines()
                .filter(|x| x.starts_with("engine\t"))
                .count(),
            4
        );
        assert!(catalog.contains("no-input-or-state-coupling"));
    }
}
