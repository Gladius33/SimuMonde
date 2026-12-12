//! Explicit fictional routes. No model switching, silent transfer or blended state.
use crate::{
    BioGears820, Pulse440, cellml_feedforward, cellml_passive, cellml_reviewed_series, copd_panel,
    copd_timing, copd_timing_panel, cross_provider_volume, exercise_panel,
    experiment::SCHEMA as NEUTRAL_SCHEMA,
    osp_adult_profile, osp_gim_author_paired, osp_gim_profile_events, osp_paired_reference,
    osp_pkml_reference, osp_profile_projection, osp_transport_reference, pbpk_reference,
    physipkpd_handoff,
    request::{ScenarioDocument, lower_experiment},
    sbml_reference, tissue_assay,
};

pub const ROUTER_SCHEMA: &str = "simumonde-fictional-study-router-v1";
const STARTING_CONDITION: &str = "simumonde-synthetic-condition-scenario-v1";
const CONDITIONED_PROGRAM: &str = "simumonde-synthetic-conditioned-program-v1";
const CONDITIONED_COMPARISON: &str = "simumonde-synthetic-conditioned-comparison-v1";
pub const MAX_DOCUMENT: usize = crate::scenario::MAX_SCENARIO_BYTES + 128;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    Pulse,
    BioGears,
    PhysiCell,
    PhysiPkpdField,
    OspTransport,
    OspKnownPkml,
    OspGimProfileEvents,
    OspGimAuthorPaired,
    OspAdultProfile,
    OspProfileToKnownPkml,
    OspPairedKnownPkml,
    RoadRunner,
    RoadRunnerPbpk,
    LibOpenCor,
    LibOpenCorReviewed,
    LibOpenCorFeedforward,
    PulseCellmlVolume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingKind {
    File,
    Directory,
    TrustedSha256,
}

pub type BindingGroup = (&'static str, &'static [(&'static str, BindingKind)]);

const NATIVE_PROBE_BINDINGS: &[(&str, BindingKind)] = &[
    ("native-probe", BindingKind::File),
    ("native-data-root", BindingKind::Directory),
];

const REVIEWED_CELLML_BINDINGS: &[(&str, BindingKind)] = &[
    ("python", BindingKind::File),
    ("helper", BindingKind::File),
    ("reviewed-snapshot", BindingKind::File),
    ("snapshot-pins", BindingKind::File),
    ("reviewed-profile", BindingKind::File),
    ("reviewed-profile-pin", BindingKind::TrustedSha256),
    ("native-wheel", BindingKind::File),
];

impl Engine {
    pub fn id(self) -> &'static str {
        match self {
            Self::Pulse => "pulse-4.4.0",
            Self::BioGears => "biogears-8.2.0",
            Self::PhysiCell => "physicell-1.14.2",
            Self::PhysiPkpdField => physipkpd_handoff::ENGINE,
            Self::OspTransport => "osp-simmodel-native",
            Self::OspKnownPkml => osp_pkml_reference::ENGINE,
            Self::OspGimProfileEvents => osp_gim_profile_events::ENGINE,
            Self::OspGimAuthorPaired => osp_gim_author_paired::ENGINE,
            Self::OspAdultProfile => osp_adult_profile::ENGINE,
            Self::OspProfileToKnownPkml => osp_profile_projection::ENGINE,
            Self::OspPairedKnownPkml => osp_paired_reference::ENGINE,
            Self::RoadRunner => "roadrunner-2.11.0",
            Self::RoadRunnerPbpk => "roadrunner-pbpk-reference-2.11.0",
            Self::LibOpenCor => "libopencor-1.20261113.0",
            Self::LibOpenCorReviewed => cellml_reviewed_series::ENGINE,
            Self::LibOpenCorFeedforward => cellml_feedforward::ROUTE_ID,
            Self::PulseCellmlVolume => cross_provider_volume::ROUTE_ID,
        }
    }

    pub fn scope(self) -> &'static str {
        match self {
            Self::Pulse | Self::BioGears => "fictional-provider-owned-physiology-only",
            Self::PhysiCell => "seed-sensitivity-only-not-treatment",
            Self::PhysiPkpdField => physipkpd_handoff::SCOPE,
            Self::OspTransport => "anonymous-multicompartment-mathematics-only",
            Self::OspKnownPkml => osp_pkml_reference::SCOPE,
            Self::OspGimProfileEvents => osp_gim_profile_events::SCOPE,
            Self::OspGimAuthorPaired => osp_gim_author_paired::SCOPE,
            Self::OspAdultProfile => osp_adult_profile::SCOPE,
            Self::OspProfileToKnownPkml => osp_profile_projection::SCOPE,
            Self::OspPairedKnownPkml => osp_paired_reference::SCOPE,
            Self::RoadRunner => "bounded-inert-sbml-mathematics-only",
            Self::RoadRunnerPbpk => "published-pbpk-fictional-numerical-reference-only",
            Self::LibOpenCor => cellml_passive::SCOPE,
            Self::LibOpenCorReviewed => cellml_reviewed_series::SCOPE,
            Self::LibOpenCorFeedforward => cellml_feedforward::ROUTE_SCOPE,
            Self::PulseCellmlVolume => cross_provider_volume::SCOPE,
        }
    }

    pub fn operator_groups(self) -> &'static [BindingGroup] {
        use BindingKind::{Directory as Dir, File, TrustedSha256 as Hash};
        match self {
            Self::Pulse | Self::BioGears => &[("runtime", NATIVE_PROBE_BINDINGS)],
            Self::PhysiCell => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("native-binary", File),
                    ("native-binary-pin", Hash),
                    ("upstream-config", File),
                ],
            )],
            Self::PhysiPkpdField => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("native-binary", File),
                    ("native-binary-pin", Hash),
                ],
            )],
            Self::OspTransport => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("runtime-root", Dir),
                    ("fixtures-root", Dir),
                ],
            )],
            Self::OspKnownPkml | Self::OspProfileToKnownPkml | Self::OspPairedKnownPkml => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("runtime-archive", File),
                    ("pkml-reference", File),
                    ("sdk-root", Dir),
                ],
            )],
            Self::OspGimProfileEvents => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("runtime-archive", File),
                    ("model-reference", File),
                    ("parameter-workbook", File),
                ],
            )],
            Self::OspGimAuthorPaired => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("runtime-archive", File),
                    ("model-reference", File),
                    ("parameter-workbook", File),
                    ("author-reference-script", File),
                ],
            )],
            Self::OspAdultProfile => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("runtime-archive", File),
                    ("sdk-root", Dir),
                ],
            )],
            Self::RoadRunner => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("native-module-root", Dir),
                    ("python-library-root", Dir),
                ],
            )],
            Self::RoadRunnerPbpk => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("native-module-root", Dir),
                    ("python-library-root", Dir),
                    ("model-reference", File),
                ],
            )],
            Self::LibOpenCor => &[(
                "runtime",
                &[
                    ("python", File),
                    ("helper", File),
                    ("native-module-root", Dir),
                ],
            )],
            Self::LibOpenCorReviewed => &[("runtime", REVIEWED_CELLML_BINDINGS)],
            Self::LibOpenCorFeedforward => &[
                ("source", REVIEWED_CELLML_BINDINGS),
                ("target", REVIEWED_CELLML_BINDINGS),
            ],
            Self::PulseCellmlVolume => &[
                ("source", NATIVE_PROBE_BINDINGS),
                ("target", REVIEWED_CELLML_BINDINGS),
            ],
        }
    }

    pub fn operator_arguments(self) -> usize {
        self.operator_groups()
            .iter()
            .map(|(_, slots)| slots.len())
            .sum()
    }

    pub fn wire_model(self) -> &'static str {
        match self {
            Self::Pulse | Self::BioGears => NEUTRAL_SCHEMA,
            Self::PhysiCell => tissue_assay::SCHEMA,
            Self::PhysiPkpdField => physipkpd_handoff::SCHEMA,
            Self::OspTransport => "simumonde-osp-transport-reference-request-v1",
            Self::OspKnownPkml => osp_pkml_reference::SCHEMA,
            Self::OspGimProfileEvents => osp_gim_profile_events::SCHEMA,
            Self::OspGimAuthorPaired => osp_gim_author_paired::SCHEMA,
            Self::OspAdultProfile => osp_adult_profile::SCHEMA,
            Self::OspProfileToKnownPkml => osp_profile_projection::SCHEMA,
            Self::OspPairedKnownPkml => osp_paired_reference::SCHEMA,
            Self::RoadRunner => sbml_reference::REQUEST_SCHEMA,
            Self::RoadRunnerPbpk => pbpk_reference::SCHEMA,
            Self::LibOpenCor => cellml_passive::SCHEMA,
            Self::LibOpenCorReviewed => cellml_reviewed_series::SCHEMA,
            Self::LibOpenCorFeedforward => cellml_feedforward::REQUEST,
            Self::PulseCellmlVolume => cross_provider_volume::SCHEMA,
        }
    }
}

pub const ENGINES: [Engine; 17] = [
    Engine::Pulse,
    Engine::BioGears,
    Engine::PhysiCell,
    Engine::PhysiPkpdField,
    Engine::OspTransport,
    Engine::OspKnownPkml,
    Engine::OspGimProfileEvents,
    Engine::OspAdultProfile,
    Engine::OspProfileToKnownPkml,
    Engine::OspPairedKnownPkml,
    Engine::RoadRunner,
    Engine::RoadRunnerPbpk,
    Engine::LibOpenCor,
    Engine::LibOpenCorReviewed,
    Engine::LibOpenCorFeedforward,
    Engine::PulseCellmlVolume,
    Engine::OspGimAuthorPaired,
];

#[derive(Debug)]
pub struct Routed<'a> {
    pub engine: Engine,
    pub payload: &'a [u8],
}

fn engine_by_id(id: &str) -> Option<Engine> {
    ENGINES.into_iter().find(|e| e.id() == id)
}

pub fn operator_contract_for(id: &str) -> Option<String> {
    use std::fmt::Write as _;
    let engine = engine_by_id(id)?;
    let mut result = format!(
        "simumonde-fictional-operator-contract-v1\t{}\t{}\t{}\tdeclared-only\tno-model-executed\tclinical-use-unsupported\n",
        engine.id(),
        engine.scope(),
        engine.operator_arguments()
    );
    let mut position = 1;
    for (group, slots) in engine.operator_groups() {
        for (role, kind) in *slots {
            let kind = match kind {
                BindingKind::File => "configured-file",
                BindingKind::Directory => "configured-directory",
                BindingKind::TrustedSha256 => "trusted-sha256",
            };
            writeln!(result, "binding\t{position}\t{group}\t{role}\t{kind}").unwrap();
            position += 1;
        }
    }
    Some(result)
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
    for engine in [Engine::Pulse, Engine::BioGears] {
        writeln!(
            body,
            "input-family\t{}\t{STARTING_CONDITION}\tfictional-starting-condition-only",
            engine.id()
        )
        .unwrap();
    }
    for engine in [Engine::Pulse, Engine::BioGears] {
        writeln!(
            body,
            "input-family\t{}\t{}\tfictional-panel-matched-within-profile-only",
            engine.id(),
            exercise_panel::SCHEMA
        )
        .unwrap();
    }
    writeln!(
        body,
        "input-family\t{}\t{}\tfictional-panel-no-clinical-use",
        Engine::Pulse.id(),
        copd_panel::SCHEMA,
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\tfictional-panel-with-explicit-withdrawal-not-clinical",
        Engine::Pulse.id(),
        copd_panel::WINDOW_SCHEMA,
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\tpaired-fictional-withdrawal-timing-not-clinical",
        Engine::Pulse.id(),
        copd_timing::SCHEMA,
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\tfour-separated-fictional-timing-studies-not-clinical",
        Engine::Pulse.id(),
        copd_timing_panel::SCHEMA,
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\tfour-separated-fictional-timing-studies-with-observations-not-clinical",
        Engine::Pulse.id(),
        copd_timing_panel::TRAJECTORY_SCHEMA,
    )
    .unwrap();
    if Pulse440::declared_capabilities().conditioned_program {
        writeln!(
            body,
            "input-family\t{}\t{CONDITIONED_PROGRAM}\tdeclared-fictional-control-only",
            Engine::Pulse.id()
        )
        .unwrap();
        writeln!(
            body,
            "input-family\t{}\t{CONDITIONED_COMPARISON}\tmatched-independent-runs",
            Engine::Pulse.id()
        )
        .unwrap();
    }
    writeln!(
        body,
        "input-family\t{}\t{}\tsample-before-rate-change",
        Engine::RoadRunner.id(),
        sbml_reference::PROGRAM_SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\tindependent-matched-start-comparison",
        Engine::RoadRunner.id(),
        sbml_reference::PAIR_SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\toperator-reviewed-time-zero-settings",
        Engine::LibOpenCorReviewed.id(),
        cellml_reviewed_series::INITIAL_SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\toperator-reviewed-absolute-clock-fresh-segment",
        Engine::LibOpenCorReviewed.id(),
        cellml_reviewed_series::SEGMENT_SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\tdirect-built-in-litre-observation",
        Engine::LibOpenCorReviewed.id(),
        cellml_reviewed_series::VOLUME_SCHEMA
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\tphysical-grid-with-explicit-reviewed-second-or-minute-clock",
        Engine::LibOpenCorReviewed.id(),
        cellml_reviewed_series::CLOCKED_VOLUME_SCHEMA,
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\tabsolute-physical-start-with-a-reviewed-model-clock",
        Engine::LibOpenCorReviewed.id(),
        cellml_reviewed_series::CLOCKED_SEGMENT_SCHEMA,
    )
    .unwrap();
    writeln!(
        body,
        "input-family\t{}\t{}\texplicit-unlinked-control-on-the-same-target-grid",
        Engine::LibOpenCorFeedforward.id(),
        cellml_feedforward::CONTRAST,
    )
    .unwrap();
    for family in [
        cellml_feedforward::VOLUME,
        cellml_feedforward::VOLUME_CONTRAST,
        cellml_feedforward::CLOCKED_VOLUME,
        cellml_feedforward::CLOCKED_CONTRAST,
    ] {
        writeln!(
            body,
            "input-family\t{}\t{}\tstrict-built-in-litre-without-conversion",
            Engine::LibOpenCorFeedforward.id(),
            family,
        )
        .unwrap();
    }
    body.push_str(
        "policy\texplicit-route-only\tno-fallback\tno-implicit-input-or-state-coupling\n",
    );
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
    let engine = engine_by_id(name).ok_or(UnsupportedEngine)?;
    let declared = payload.split('\n').next();
    if copd_panel::is_panel_document(payload.as_bytes()) {
        if engine != Engine::Pulse {
            return Err(UnsupportedPayload);
        }
        let bytes = payload.as_bytes();
        copd_panel::Panel::parse(bytes).map_err(|_| InvalidPayload)?;
        return Ok(Routed {
            engine,
            payload: bytes,
        });
    }
    if copd_timing_panel::is_panel_document(payload.as_bytes()) {
        if engine != Engine::Pulse {
            return Err(UnsupportedPayload);
        }
        let bytes = payload.as_bytes();
        copd_timing_panel::TimingPanel::parse(bytes).map_err(|_| InvalidPayload)?;
        return Ok(Routed {
            engine,
            payload: bytes,
        });
    }
    if copd_timing::is_timing_document(payload.as_bytes()) {
        if engine != Engine::Pulse {
            return Err(UnsupportedPayload);
        }
        let bytes = payload.as_bytes();
        copd_timing::TimingPair::parse(bytes).map_err(|_| InvalidPayload)?;
        return Ok(Routed {
            engine,
            payload: bytes,
        });
    }
    let native_condition = matches!(engine, Engine::Pulse | Engine::BioGears)
        && matches!(
            declared,
            Some(
                STARTING_CONDITION
                    | CONDITIONED_PROGRAM
                    | CONDITIONED_COMPARISON
                    | exercise_panel::SCHEMA
            )
        );
    if declared != Some(engine.wire_model())
        && !native_condition
        && !(engine == Engine::LibOpenCorReviewed
            && matches!(
                declared,
                Some(
                    cellml_reviewed_series::INITIAL_SCHEMA
                        | cellml_reviewed_series::SEGMENT_SCHEMA
                        | cellml_reviewed_series::VOLUME_SCHEMA
                        | cellml_reviewed_series::CLOCKED_VOLUME_SCHEMA
                        | cellml_reviewed_series::CLOCKED_SEGMENT_SCHEMA
                )
            ))
        && !(engine == Engine::LibOpenCorFeedforward
            && matches!(
                declared,
                Some(
                    cellml_feedforward::CONTRAST
                        | cellml_feedforward::VOLUME
                        | cellml_feedforward::VOLUME_CONTRAST
                        | cellml_feedforward::CLOCKED_VOLUME
                        | cellml_feedforward::CLOCKED_CONTRAST
                )
            ))
        && !(engine == Engine::RoadRunner
            && matches!(
                declared,
                Some(sbml_reference::PROGRAM_SCHEMA | sbml_reference::PAIR_SCHEMA)
            ))
    {
        return Err(InvalidPayload);
    }
    let bytes = payload.as_bytes();
    match engine {
        Engine::Pulse | Engine::BioGears if declared == Some(exercise_panel::SCHEMA) => {
            let panel = exercise_panel::Panel::parse(bytes).map_err(|_| InvalidPayload)?;
            if panel.provider.id() != engine.id() {
                return Err(UnsupportedPayload);
            }
        }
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
        Engine::PhysiPkpdField => {
            physipkpd_handoff::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::OspTransport => {
            if !osp_transport_reference::accepts(bytes) {
                return Err(InvalidPayload);
            }
        }
        Engine::OspKnownPkml => {
            if !osp_pkml_reference::accepts(bytes) {
                return Err(InvalidPayload);
            }
        }
        Engine::OspGimAuthorPaired => {
            if !osp_gim_author_paired::accepts(bytes) {
                return Err(InvalidPayload);
            }
        }
        Engine::OspGimProfileEvents => {
            if !osp_gim_profile_events::accepts(bytes) {
                return Err(InvalidPayload);
            }
        }
        Engine::OspAdultProfile => {
            osp_adult_profile::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::OspProfileToKnownPkml => {
            osp_profile_projection::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::OspPairedKnownPkml => {
            osp_paired_reference::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::RoadRunnerPbpk => {
            pbpk_reference::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::LibOpenCor => {
            cellml_passive::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::LibOpenCorReviewed => {
            cellml_reviewed_series::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::LibOpenCorFeedforward => {
            cellml_feedforward::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::PulseCellmlVolume => {
            cross_provider_volume::parse(bytes).ok_or(InvalidPayload)?;
        }
        Engine::RoadRunner => {
            if declared == Some(sbml_reference::PAIR_SCHEMA) {
                sbml_reference::parse_program_pair(bytes).ok_or(InvalidPayload)?;
            } else {
                sbml_reference::parse(bytes).ok_or(InvalidPayload)?;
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
            ENGINES.len()
        );
        assert!(catalog.contains(osp_paired_reference::SCHEMA));
        assert!(catalog.contains("no-implicit-input-or-state-coupling"));
    }
    #[test]
    fn router_admits_only_the_declared_bounded_inert_scheduled_transfer() {
        let request = concat!(
            "simumonde-inert-exchange-request-v1\ninitial-inert-amount\t4\t8\n",
            "forward-rate-per-sec\t0.27\nsample-ms\t0\nsample-ms\t700\n"
        );
        let doc = format!("{ROUTER_SCHEMA}\nengine\troadrunner-2.11.0\n\n{request}");
        let got = parse(doc.as_bytes()).unwrap();
        assert_eq!(got.engine, Engine::RoadRunner);
        assert_eq!(got.payload, request.as_bytes());
        assert_eq!(got.engine.operator_arguments(), 4);
        for bad in [
            doc.replace("roadrunner-2.11.0", "auto"),
            doc.replace("roadrunner-2.11.0", "pulse-4.4.0"),
            doc.replace("initial-inert-amount", "patient-mass"),
            format!("{doc}model\thttps://example.invalid/sbml\n"),
        ] {
            assert!(parse(bad.as_bytes()).is_err());
        }
    }
}
