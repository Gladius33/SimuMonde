//! Two isolated runs of one declared fictional model. The adapter exposes no
//! care settings, dosing, recommendations, or clinical interpretation.
use super::{
    AirwayEvent, AirwayObservation, AirwayPlan, AirwayTrace, SCHEMA, decode_native_observations,
    offset,
};
use crate::{
    Pulse440, RUN_TIMEOUT, SexModel, SimulationError, SimulationProvider, run_bounded_with_cap,
    scenario::{MAX_SCENARIO_BYTES, ScenarioError},
};
use std::process::{Command, Stdio};

pub const SUPPORT_SCHEMA: &str = "simumonde-synthetic-airway-support-comparison-v1";
pub const SUPPORT_SET_SCHEMA: &str = "simumonde-synthetic-airway-support-set-v1";
pub const VIRTUAL_SUPPORT: &str = "pulse-default-virtual-support-v1";
pub const SHOWCASE_SUPPORT: &str = "pulse-showcase-inhaled-training-v1";
pub const ALTERNATE_SUPPORT: &str = "pulse-alternate-virtual-support-v1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SupportPreset {
    Default,
    Alternate,
    UpstreamShowcase,
}

impl SupportPreset {
    fn parse(value: &str) -> Option<Self> {
        match value {
            VIRTUAL_SUPPORT => Some(Self::Default),
            ALTERNATE_SUPPORT => Some(Self::Alternate),
            SHOWCASE_SUPPORT => Some(Self::UpstreamShowcase),
            _ => None,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Default => VIRTUAL_SUPPORT,
            Self::Alternate => ALTERNATE_SUPPORT,
            Self::UpstreamShowcase => SHOWCASE_SUPPORT,
        }
    }
}

pub struct AirwaySupportComparison {
    plan: AirwayPlan,
    support_ms: u32,
    preset: SupportPreset,
}

impl AirwaySupportComparison {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(bytes)
            .ok()
            .filter(|text| text.is_ascii())
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut lines = text.split('\n');
        if lines.next() != Some(SUPPORT_SCHEMA) {
            return Err(BadSchema);
        }
        let profile = lines.next().ok_or(BadSchema)?;
        let event = lines.next().ok_or(BadSchema)?;
        let support: Vec<_> = lines.next().ok_or(BadSchema)?.split('\t').collect();
        let ["support", preset, start] = support.as_slice() else {
            return Err(BadSchema);
        };
        let preset = SupportPreset::parse(preset).ok_or(BadSchema)?;
        let support_ms = offset(start)?;
        let mut base = format!("{SCHEMA}\n{profile}\n{event}\n");
        for row in lines {
            base.push_str(row);
            base.push('\n');
        }
        let plan = AirwayPlan::parse(base.as_bytes())?;
        if plan.event != AirwayEvent::Obstruction
            || support_ms <= plan.onset_ms
            || plan.grid.last().is_none_or(|last| support_ms >= *last)
            || plan.grid.binary_search(&support_ms).is_err()
        {
            return Err(BadValue);
        }
        Ok(Self {
            plan,
            support_ms,
            preset,
        })
    }

    pub fn onset_ms(&self) -> u32 {
        self.plan.onset_ms
    }

    pub fn preset_id(&self) -> &'static str {
        self.preset.id()
    }

    pub fn requires_upstream_showcase(&self) -> bool {
        self.preset == SupportPreset::UpstreamShowcase
    }

    pub fn support_ms(&self) -> u32 {
        self.support_ms
    }
}

/// A bounded batch with one declared fictional profile, onset, and observation grid.
pub struct AirwaySupportSet {
    sample: AirwaySupportComparison,
    presets: Vec<SupportPreset>,
}

impl AirwaySupportSet {
    pub fn parse(bytes: &[u8]) -> Result<Self, ScenarioError> {
        use ScenarioError::{BadEncoding, BadSchema, BadValue, TooLarge};
        if bytes.len() > MAX_SCENARIO_BYTES {
            return Err(TooLarge);
        }
        let text = std::str::from_utf8(bytes)
            .ok()
            .filter(|text| text.is_ascii())
            .ok_or(BadEncoding)?
            .strip_suffix('\n')
            .ok_or(BadSchema)?;
        let mut lines = text.split('\n');
        if lines.next() != Some(SUPPORT_SET_SCHEMA) {
            return Err(BadSchema);
        }
        let profile = lines.next().ok_or(BadSchema)?;
        let event = lines.next().ok_or(BadSchema)?;
        let mut set = lines.next().ok_or(BadSchema)?.split('\t');
        if set.next() != Some("support-set") {
            return Err(BadSchema);
        }
        let start = set.next().ok_or(BadSchema)?;
        let mut presets = Vec::new();
        for token in set {
            let preset = SupportPreset::parse(token).ok_or(BadValue)?;
            if presets.len() == 3 || presets.contains(&preset) {
                return Err(BadValue);
            }
            presets.push(preset);
        }
        if presets.len() < 2 {
            return Err(BadValue);
        }
        let first = presets[0].id();
        let mut document =
            format!("{SUPPORT_SCHEMA}\n{profile}\n{event}\nsupport\t{first}\t{start}\n");
        for line in lines {
            document.push_str(line);
            document.push('\n');
        }
        let sample = AirwaySupportComparison::parse(document.as_bytes())?;
        Ok(Self { sample, presets })
    }

    pub fn preset_ids(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.presets.iter().map(|preset| preset.id())
    }

    pub fn onset_ms(&self) -> u32 {
        self.sample.onset_ms()
    }

    pub fn support_ms(&self) -> u32 {
        self.sample.support_ms()
    }

    pub fn requires_upstream_showcase(&self) -> bool {
        self.presets.contains(&SupportPreset::UpstreamShowcase)
    }
}

#[derive(Debug)]
pub struct AirwaySupportTrace {
    pub revision: String,
    pub shared_through_support_boundary: usize,
    pub first_modeled_difference_ms: Option<u32>,
    pub pairs: Vec<[AirwayObservation; 2]>,
}

fn signature(row: &AirwayObservation) -> [u64; 4] {
    [
        row.modeled_blood_oxygen_saturation.to_bits(),
        row.heart_rate_per_min.to_bits(),
        row.respiration_per_min.to_bits(),
        row.tidal_volume_ml.to_bits(),
    ]
}

fn compare(
    request: &AirwaySupportComparison,
    reference: &AirwayTrace,
    alternate: AirwayTrace,
) -> Result<AirwaySupportTrace, SimulationError> {
    use SimulationError::{IncompatibleBaseline, InvalidProviderOutput as Invalid};
    if reference.revision != alternate.revision
        || !reference.event_accepted
        || !alternate.event_accepted
        || reference.observations.len() != request.plan.grid.len()
        || alternate.observations.len() != request.plan.grid.len()
    {
        return Err(Invalid);
    }
    let mut shared_through_support_boundary = 0;
    let mut first_modeled_difference_ms = None;
    let mut pairs = Vec::with_capacity(request.plan.grid.len());
    for (a, b) in reference
        .observations
        .iter()
        .copied()
        .zip(alternate.observations)
    {
        if a.offset_ms != b.offset_ms || a.native_clock_s.to_bits() != b.native_clock_s.to_bits() {
            return Err(Invalid);
        }
        let different = signature(&a) != signature(&b);
        if a.offset_ms <= request.support_ms {
            if different {
                return Err(IncompatibleBaseline);
            }
            shared_through_support_boundary += 1;
        } else if different && first_modeled_difference_ms.is_none() {
            first_modeled_difference_ms = Some(a.offset_ms);
        }
        pairs.push([a, b]);
    }
    Ok(AirwaySupportTrace {
        revision: reference.revision.clone(),
        shared_through_support_boundary,
        first_modeled_difference_ms,
        pairs,
    })
}

fn decode_arm(
    bytes: &[u8],
    request: &AirwaySupportComparison,
    revision: &str,
    support: &str,
) -> Result<AirwayTrace, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let (header, body) = std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| text.strip_suffix('\n'))
        .and_then(|text| text.split_once('\n'))
        .ok_or(Invalid)?;
    let fields: Vec<_> = header.split('\t').collect();
    let [
        "simumonde-native-airway-support-arm-v1",
        "pulse-4.4.0",
        "4.4.0",
        got,
        event,
        onset,
        magnitude,
        count,
        got_support,
        got_start,
        "boundary-observed-before-event",
    ] = fields.as_slice()
    else {
        return Err(Invalid);
    };
    if *got_support != support || got_start.parse::<u32>() != Ok(request.support_ms) {
        return Err(Invalid);
    }
    let (rows, footer) = body.rsplit_once('\n').ok_or(Invalid)?;
    let footer: Vec<_> = footer.split('\t').collect();
    let ["complete", end, "event-accepted", ack] = footer.as_slice() else {
        return Err(Invalid);
    };
    let expected_ack = match support {
        "none" => "no-support",
        SHOWCASE_SUPPORT => "inhaler-observed",
        _ => "support-accepted",
    };
    if *ack != expected_ack {
        return Err(Invalid);
    }
    let wire = format!(
        "simumonde-native-airway-transition-v1\tpulse-4.4.0\t4.4.0\t{got}\t{event}\t{onset}\t{magnitude}\t{count}\tboundary-observed-before-event\n{rows}\ncomplete\t{end}\tevent-accepted\n",
    );
    decode_native_observations(
        wire.as_bytes(),
        &request.plan,
        revision,
        (support == SHOWCASE_SUPPORT).then_some(request.support_ms),
    )
}

#[derive(Debug)]
pub struct AirwaySetTrace {
    pub revision: String,
    pub reference: Vec<AirwayObservation>,
    pub variants: Vec<AirwaySetVariant>,
}

#[derive(Debug)]
pub struct AirwaySetVariant {
    pub preset: &'static str,
    pub shared_through_support_boundary: usize,
    pub first_modeled_difference_ms: Option<u32>,
    pub observations: Vec<AirwayObservation>,
}

fn assemble_set(
    request: &AirwaySupportSet,
    mut run_arm: impl FnMut(&str) -> Result<AirwayTrace, SimulationError>,
) -> Result<AirwaySetTrace, SimulationError> {
    let reference = run_arm("none")?;
    let mut variants = Vec::with_capacity(request.presets.len());
    for id in request.preset_ids() {
        let arc = compare(&request.sample, &reference, run_arm(id)?)?;
        variants.push(AirwaySetVariant {
            preset: id,
            shared_through_support_boundary: arc.shared_through_support_boundary,
            first_modeled_difference_ms: arc.first_modeled_difference_ms,
            observations: arc.pairs.into_iter().map(|[_, branch]| branch).collect(),
        });
    }
    Ok(AirwaySetTrace {
        revision: reference.revision,
        reference: reference.observations,
        variants,
    })
}

impl Pulse440 {
    pub(crate) fn check_upstream_showcase(&self, revision: &str) -> Result<(), SimulationError> {
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--inhaled-training-contract")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, RUN_TIMEOUT, 256)?;
        let expected = format!(
            "simumonde-native-inhaled-training-contract-v1\t{}\t{SHOWCASE_SUPPORT}\n",
            revision,
        );
        if raw != expected.as_bytes() {
            return Err(SimulationError::InvalidProviderOutput);
        }
        Ok(())
    }

    fn airway_support_arm(
        &self,
        request: &AirwaySupportComparison,
        support: &str,
        revision: &str,
    ) -> Result<AirwayTrace, SimulationError> {
        let p = request.plan.profile;
        let sex = match p.sex_model {
            SexModel::Male => "male",
            SexModel::Female => "female",
        };
        let mut command = Command::new(&self.executable);
        command
            .current_dir(&self.data_root)
            .arg("--airway-support-comparison-arm")
            .arg(&self.data_root)
            .arg(sex)
            .arg(p.age_years.to_string())
            .arg(p.height_m.to_string())
            .arg(p.weight_kg.to_string())
            .arg(request.plan.event.id())
            .arg(request.plan.onset_ms.to_string())
            .arg(request.plan.level.to_string())
            .arg(support)
            .arg(request.support_ms.to_string())
            .args(request.plan.grid.iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("LC_ALL", "C");
        let raw = run_bounded_with_cap(command, RUN_TIMEOUT, 4096)?;
        decode_arm(&raw, request, revision, support)
    }

    /// Compare separate pinned native instances, with no efficacy inference.
    pub fn run_airway_support_comparison(
        &self,
        request: &AirwaySupportComparison,
    ) -> Result<AirwaySupportTrace, SimulationError> {
        let info = self.inspect_native()?;
        if request.requires_upstream_showcase() {
            self.check_upstream_showcase(&info.revision)?;
        }
        let arm = |id| self.airway_support_arm(request, id, &info.revision);
        compare(request, &arm("none")?, arm(request.preset_id())?)
    }

    /// Run one reference and each declared arm. Any failed arm invalidates the batch.
    pub fn run_airway_support_set(
        &self,
        request: &AirwaySupportSet,
    ) -> Result<AirwaySetTrace, SimulationError> {
        let info = self.inspect_native()?;
        if request.requires_upstream_showcase() {
            self.check_upstream_showcase(&info.revision)?;
        }
        assemble_set(request, |id| {
            self.airway_support_arm(&request.sample, id, &info.revision)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DOC: &str = "simumonde-synthetic-airway-support-comparison-v1\nprofile\tmale\t39\t1.76\t72\nevent\tpulse-airway-obstruction-v1\t1000\t0.35\nsupport\tpulse-default-virtual-support-v1\t2000\nsample\t0\nsample\t1000\nsample\t2000\nsample\t4000\n";
    fn raw(kind: &str, ack: &str, value: &str) -> String {
        format!(
            "simumonde-native-airway-support-arm-v1\tpulse-4.4.0\t4.4.0\t5e29e5b\tpulse-airway-obstruction-v1\t1000\t0.35\t4\t{kind}\t2000\tboundary-observed-before-event\nobservation\t0\t5\t0.97\t70\t12\t493\nobservation\t1000\t6\t0.97\t70\t12\t493\nobservation\t2000\t7\t0.96\t70\t12\t492\nobservation\t4000\t9\t{value}\t70\t12\t492\ncomplete\t4000\tevent-accepted\t{ack}\n",
        )
    }

    #[test]
    fn support_set_accepts_distinct_ordered_presets_on_one_declared_grid() {
        let doc = DOC.replace(SUPPORT_SCHEMA, SUPPORT_SET_SCHEMA).replace(
            &format!("support\t{VIRTUAL_SUPPORT}\t2000"),
            &format!("support-set\t2000\t{SHOWCASE_SUPPORT}\t{VIRTUAL_SUPPORT}"),
        );
        let set = AirwaySupportSet::parse(doc.as_bytes()).unwrap();
        assert_eq!(
            set.preset_ids().collect::<Vec<_>>(),
            [SHOWCASE_SUPPORT, VIRTUAL_SUPPORT]
        );
        assert_eq!((set.onset_ms(), set.support_ms()), (1000, 2000));
        assert!(set.requires_upstream_showcase());
        for corrupt in [
            doc.replace(VIRTUAL_SUPPORT, SHOWCASE_SUPPORT),
            doc.replace(VIRTUAL_SUPPORT, "none"),
            doc.replace(SHOWCASE_SUPPORT, "raw-model-action"),
            doc.replace("support-set\t2000", "support-set\t4000"),
            doc.replace(&format!("\t{VIRTUAL_SUPPORT}"), ""),
        ] {
            assert!(AirwaySupportSet::parse(corrupt.as_bytes()).is_err());
        }
    }

    #[test]
    fn one_reference_and_ordered_native_arms_are_atomic() {
        let doc = DOC.replace(SUPPORT_SCHEMA, SUPPORT_SET_SCHEMA).replace(
            &format!("support\t{VIRTUAL_SUPPORT}\t2000"),
            &format!("support-set\t2000\t{ALTERNATE_SUPPORT}\t{VIRTUAL_SUPPORT}"),
        );
        let set = AirwaySupportSet::parse(doc.as_bytes()).unwrap();
        let mut calls = Vec::new();
        let stage = |id: &str| {
            let (ack, value) = match id {
                "none" => ("no-support", "0.95"),
                ALTERNATE_SUPPORT => ("support-accepted", "0.94"),
                VIRTUAL_SUPPORT => ("support-accepted", "0.96"),
                _ => panic!("unexpected native arm"),
            };
            decode_arm(raw(id, ack, value).as_bytes(), &set.sample, "5e29e5b", id)
        };
        let success = assemble_set(&set, |id| {
            calls.push(id.to_owned());
            stage(id)
        })
        .unwrap();
        assert_eq!(calls, ["none", ALTERNATE_SUPPORT, VIRTUAL_SUPPORT]);
        assert_eq!(success.reference.len(), 4);
        assert_eq!(success.variants.len(), 2);
        for arm in success.variants {
            assert_eq!(arm.first_modeled_difference_ms, Some(4000));
            assert_eq!(arm.shared_through_support_boundary, 3);
        }
        let result = assemble_set(&set, |id| {
            if id == VIRTUAL_SUPPORT {
                Err(SimulationError::InvalidProviderOutput)
            } else {
                stage(id)
            }
        });
        assert!(result.is_err());
    }

    #[test]
    fn one_declared_model_action_occurs_after_onset_and_has_no_care_setting() {
        let test = AirwaySupportComparison::parse(DOC.as_bytes()).unwrap();
        assert_eq!(test.support_ms(), 2000);
        for bad in [
            DOC.replace("\t2000\nsample\t0", "\t1000\nsample\t0"),
            DOC.replace("\t2000\nsample\t0", "\t4000\nsample\t0"),
            DOC.replace("sample\t2000\n", ""),
            DOC.replace(VIRTUAL_SUPPORT, "other"),
            DOC.replace("support\t", "device-setting\t"),
            DOC.replace("sample\t4000", "sample\t4000\tsetting"),
        ] {
            assert!(AirwaySupportComparison::parse(bad.as_bytes()).is_err());
        }
    }

    #[test]
    fn alternate_preset_is_explicit_and_never_accepts_a_mislabeled_native_arm() {
        let doc = DOC.replace(VIRTUAL_SUPPORT, ALTERNATE_SUPPORT);
        let request = AirwaySupportComparison::parse(doc.as_bytes()).unwrap();
        assert_eq!(request.preset_id(), ALTERNATE_SUPPORT);
        let correct = raw(ALTERNATE_SUPPORT, "support-accepted", "0.94");
        let wrong = raw(VIRTUAL_SUPPORT, "support-accepted", "0.94");
        let unacknowledged = raw(ALTERNATE_SUPPORT, "no-support", "0.94");
        assert!(decode_arm(correct.as_bytes(), &request, "5e29e5b", request.preset_id()).is_ok());
        for corrupt in [wrong, unacknowledged] {
            assert!(
                decode_arm(corrupt.as_bytes(), &request, "5e29e5b", request.preset_id()).is_err()
            );
        }
    }

    #[test]
    fn only_a_post_action_showcase_can_report_a_native_zero_breath_signal() {
        let doc = DOC.replace(VIRTUAL_SUPPORT, SHOWCASE_SUPPORT);
        let request = AirwaySupportComparison::parse(doc.as_bytes()).unwrap();
        let decode_demo =
            |body: &str| decode_arm(body.as_bytes(), &request, "5e29e5b", SHOWCASE_SUPPORT);
        let valid = raw(SHOWCASE_SUPPORT, "inhaler-observed", "0.94");
        let zero = valid.replace("4000\t9\t0.94\t70\t12\t492", "4000\t9\t0.94\t70\t0\t0");
        let observations = decode_demo(&zero).unwrap().observations;
        assert_eq!(
            (
                observations[3].respiration_per_min,
                observations[3].tidal_volume_ml
            ),
            (0.0, 0.0)
        );
        for invalid in [
            valid.replace("2000\t7\t0.96\t70\t12\t492", "2000\t7\t0.96\t70\t0\t0"),
            zero.replace("4000\t9\t0.94\t70", "4000\t9\t0.94\t0"),
            zero.replace(
                "70\t0\t0
complete",
                "70\tNaN\t0
complete",
            ),
        ] {
            assert!(decode_demo(&invalid).is_err());
        }
        let plain = raw("none", "no-support", "0.95")
            .replace("4000\t9\t0.95\t70\t12\t492", "4000\t9\t0.95\t70\t0\t0");
        assert!(decode_arm(plain.as_bytes(), &request, "5e29e5b", "none").is_err());
    }

    #[test]
    fn pinned_showcase_requires_native_actuation_not_just_acknowledgment() {
        let doc = DOC.replace(VIRTUAL_SUPPORT, SHOWCASE_SUPPORT);
        let request = AirwaySupportComparison::parse(doc.as_bytes()).unwrap();
        assert!(request.requires_upstream_showcase());
        let observed = raw(SHOWCASE_SUPPORT, "inhaler-observed", "0.94");
        let generic = raw(SHOWCASE_SUPPORT, "support-accepted", "0.94");
        assert!(
            decode_arm(
                observed.as_bytes(),
                &request,
                "5e29e5b",
                request.preset_id()
            )
            .is_ok()
        );
        assert!(decode_arm(generic.as_bytes(), &request, "5e29e5b", request.preset_id()).is_err());
    }

    #[test]
    fn acknowledgments_and_common_prefix_precede_any_reported_difference() {
        let test = AirwaySupportComparison::parse(DOC.as_bytes()).unwrap();
        let plain = raw("none", "no-support", "0.95");
        let applied = raw(VIRTUAL_SUPPORT, "support-accepted", "0.94");
        let evaluate = |other: &str| {
            compare(
                &test,
                &decode_arm(plain.as_bytes(), &test, "5e29e5b", "none")?,
                decode_arm(other.as_bytes(), &test, "5e29e5b", VIRTUAL_SUPPORT)?,
            )
        };
        let result = evaluate(&applied).unwrap();
        assert_eq!(result.shared_through_support_boundary, 3);
        assert_eq!(result.first_modeled_difference_ms, Some(4000));
        assert_eq!(
            evaluate(&applied.replace("0.94", "0.95"))
                .unwrap()
                .first_modeled_difference_ms,
            None
        );
        for bad in [
            applied.replace("support-accepted", "no-support"),
            applied.replace("\t2000\tboundary", "\t1000\tboundary"),
            applied.replace("\t6\t0.97", "\t6\t0.96"),
            applied.replace("5e29e5b", "0000000"),
        ] {
            assert!(evaluate(&bad).is_err());
        }
    }
}
