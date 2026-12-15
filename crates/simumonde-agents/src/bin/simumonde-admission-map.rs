//! Native backend utility; no links to the UI or domain-specific rules.
use simumonde_agents::admission::venue::map::clocked::{
    ClockedAdmissionEdit, ClockedAdmissionEditQuery, ClockedAdmissionTarget,
};
use simumonde_agents::{
    admission::{
        Request,
        venue::{
            MAX_VENUE_RESIDENTS,
            map::{
                AdmissionMap, MAX_ADMISSION_PLACES, MapSnapshot, PlaceSnapshot,
                clocked::{ClockedAdmissionMap, ClockedAdmissionQuery, ClockedAdmissionStatus},
            },
        },
    },
    occupancy::{CapacityChange, Rectangle},
    place_registry::{self, MAX_REGISTRY_BYTES, PlaceRegistry},
};
use simumonde_core::extension_checkpoint::ClockedSectionEditCheck;
use simumonde_core::{
    command_checkpoint::TypedRecoveryFile,
    command_transaction::CommandOutcome,
    extension_checkpoint::{ClockedExtensionReceiptCheck, MAX_CLOCKED_RECEIPT_QUERIES},
};
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::str::FromStr;

#[path = "support/admission_named.rs"]
mod admission_named;

#[path = "support/registry_observation_http.rs"]
mod registry_observation_http;

const USAGE: &str = "Neutral admission map: preflight | seed FILE | status FILE | catalogue FILE | catalogue-named FILE | registry-create MAP NEW-REGISTRY | registry-compose MAP NEW-REGISTRY LEFT RIGHT | registry-catalogue REGISTRY MAP [KIND] | preview-limits REFERENCE | apply-limits LIVE REFERENCE | set-limit FILE PLACE LIMIT|reset | attempt FILE SLOT X Y TIME | cancel FILE SLOT TIME | prune FILE TIME TTL | recovery-check FILE STAGE | backup FILE DESTINATION | compare LEFT RIGHT | report FILE THRESHOLD | age FILE PLACE SLOT | clock-report FILE THRESHOLD | clock-preflight TTL | clock-seed SOURCE DEST TTL | clock-status FILE | clock-origin FILE | clock-observation FILE LIMIT | clock-compare LEFT RIGHT | clock-receipts FILE | clock-catalogue FILE | clock-catalogue-named FILE | clock-registry-catalogue REGISTRY FILE REV [KIND] | registry-backup REGISTRY CLOCK REV NEW-BUNDLE | bundle-catalogue BUNDLE [KIND] | bundle-catalogue-json BUNDLE | bundle-catalogue-http BUNDLE PORT | bundle-restore-clock BUNDLE NEW-CLOCK | bundle-fork-limit BUNDLE NEW-BUNDLE KEY REV PLACE-ID LIMIT | bundle-fork-advance BUNDLE NEW-BUNDLE KEY REV ELAPSED_MS running|paused | bundle-preview-advance BUNDLE KEY REV ELAPSED_MS running|paused | clock-recovery-check FILE STAGE | clock-backup FILE DEST | clock-advance FILE KEY REV ELAPSED_MS running|paused | clock-limit FILE KEY REV PLACE LIMIT|reset | clock-limit-receipt FILE KEY REV PLACE LIMIT|reset | clock-cancel FILE KEY REV SLOT | clock-cancel-receipt FILE KEY REV SLOT | clock-attempt FILE KEY REV SLOT X Y | clock-attempt-receipt FILE KEY REV SLOT X Y | clock-preview FILE KEY REV ELAPSED_MS running|paused";
const MAX_INPUT: usize = 2 * 1024 * 1024;

#[derive(Default)]
enum Outcome {
    #[default]
    State,
    Movement(bool),
    Cancelled(Vec<usize>),
    Expired(Vec<(usize, u32)>),
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).take(7).collect();
    match run(&args, io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[OsString], input: impl Read, mut output: impl Write) -> Result<(), String> {
    let (map, outcome) = match args {
        [help] if help == "--help" || help == "-h" => {
            return writeln!(output, "{USAGE}").map_err(debug);
        }
        [operation, map, destination] if operation == "registry-create" => {
            let mut raw = Vec::new();
            input
                .take((MAX_REGISTRY_BYTES + 1) as u64)
                .read_to_end(&mut raw)
                .map_err(debug)?;
            let registry = PlaceRegistry::parse(&raw)?;
            let map = AdmissionMap::open_file(Path::new(map)).map_err(debug)?;
            registry.bind(&map)?;
            return registry.publish(Path::new(destination));
        }
        [operation, map, destination, left, right] if operation == "registry-compose" => {
            let fragment = |p: &OsString| -> Result<PlaceRegistry, String> {
                let path = Path::new(p);
                let kind = std::fs::symlink_metadata(path).map_err(debug)?.file_type();
                if !kind.is_file() {
                    return Err("expected a regular local place fragment".into());
                }
                let mut raw = Vec::new();
                std::fs::File::open(path)
                    .map_err(debug)?
                    .take((MAX_REGISTRY_BYTES + 1) as u64)
                    .read_to_end(&mut raw)
                    .map_err(debug)?;
                PlaceRegistry::parse(&raw).map_err(str::to_owned)
            };
            let registry = PlaceRegistry::compose(fragment(left)?, fragment(right)?)?;
            let map = AdmissionMap::open_file(Path::new(map)).map_err(debug)?;
            registry.bind(&map)?;
            return registry.publish(Path::new(destination));
        }
        [operation, registry, map, revision, rest @ ..]
            if operation == "clock-registry-catalogue" =>
        {
            let kind = optional_registry_kind(rest)?;
            let registry = PlaceRegistry::open(Path::new(registry))?;
            let observed = registry.observe_clocked(Path::new(map), os_value(revision)?)?;
            writeln!(
                output,
                "SM-NEUTRAL-CLOCKED-REGISTRY-CATALOGUE-V1\nfrontier\t{}\t{}",
                observed.revision, observed.ticks
            )
            .map_err(debug)?;
            return describe_registry_rows(&mut output, observed.rows, kind).map_err(debug);
        }
        [operation, registry, clock, revision, destination] if operation == "registry-backup" => {
            let registry = PlaceRegistry::open(Path::new(registry))?;
            let bundle = place_registry::ClockedRegistryBundle::capture(
                registry,
                Path::new(clock),
                os_value(revision)?,
            )?;
            return bundle.publish(Path::new(destination));
        }
        [operation, file, port] if operation == "bundle-catalogue-http" => {
            let bundle = place_registry::ClockedRegistryBundle::open(Path::new(file))?;
            return registry_observation_http::listen(
                os_value(port)?,
                &bundle.catalogue()?.to_json()?,
            )
            .map_err(debug);
        }
        [operation, file] if operation == "bundle-catalogue-json" => {
            let bundle = place_registry::ClockedRegistryBundle::open(Path::new(file))?;
            return output
                .write_all(bundle.catalogue()?.to_json()?.as_bytes())
                .map_err(debug);
        }
        [operation, file, rest @ ..] if operation == "bundle-catalogue" => {
            let kind = optional_registry_kind(rest)?;
            let bundle = place_registry::ClockedRegistryBundle::open(Path::new(file))?;
            let observed = bundle.catalogue()?;
            writeln!(
                output,
                "SM-NEUTRAL-CLOCKED-REGISTRY-CATALOGUE-V1\nfrontier\t{}\t{}",
                observed.revision, observed.ticks
            )
            .map_err(debug)?;
            return describe_registry_rows(&mut output, observed.rows, kind).map_err(debug);
        }
        [operation, file, destination] if operation == "bundle-restore-clock" => {
            let bundle = place_registry::ClockedRegistryBundle::open(Path::new(file))?;
            return bundle.restore_clock(Path::new(destination));
        }
        [operation, file, key, revision, elapsed, mode]
            if operation == "bundle-preview-advance" =>
        {
            let paused = match mode.to_str() {
                Some("paused") => true,
                Some("running") => false,
                _ => return Err("select running or paused".into()),
            };
            let bundle = place_registry::ClockedRegistryBundle::open(Path::new(file))?;
            let preview = bundle.preview_advance(
                key.to_str().ok_or("invalid command key")?,
                os_value(revision)?,
                os_value(elapsed)?,
                paused,
            )?;
            let (label, receipt) = match preview.outcome {
                CommandOutcome::Applied(receipt) => ("would-apply", receipt),
                CommandOutcome::Replayed(receipt) => ("replayed", receipt),
            };
            return writeln!(output,
                r#"{{"scope":"neutral-registry-bundle-preview-v1","outcome":"{label}","published":false,"source_revision":{},"receipt_revision":{},"receipt_ticks":{},"receipt_batch":{},"catalogue":{}}}"#,
                preview.source_revision, receipt.revision, receipt.clock_ticks,
                receipt.batch, preview.resulting_catalogue.trim_end()
            ).map_err(debug);
        }
        [operation, file, target, key, revision, place, limit]
            if operation == "bundle-fork-limit" =>
        {
            let bundle = place_registry::ClockedRegistryBundle::open(Path::new(file))?;
            let result = bundle.fork_named_limit(
                Path::new(target),
                key.to_str().ok_or("invalid command key")?,
                os_value(revision)?,
                place.to_str().ok_or("invalid place ID")?,
                os_value(limit)?,
            )?;
            let (label, receipt, published) = match result {
                CommandOutcome::Applied(receipt) => ("applied", receipt, true),
                CommandOutcome::Replayed(receipt) => ("replayed", receipt, false),
            };
            return writeln!(output,
                r#"{{"scope":"neutral-registry-bundle-limit-fork-v1","outcome":"{label}","published":{published},"receipt_revision":{},"receipt_ticks":{}}}"#,
                receipt.revision, receipt.clock_ticks
            ).map_err(debug);
        }
        [operation, file, target, key, revision, elapsed, mode]
            if operation == "bundle-fork-advance" =>
        {
            let paused = match mode.to_str() {
                Some("paused") => true,
                Some("running") => false,
                _ => return Err("select running or paused".into()),
            };
            let bundle = place_registry::ClockedRegistryBundle::open(Path::new(file))?;
            let result = bundle.fork_advance(
                Path::new(target),
                key.to_str().ok_or("invalid command key")?,
                os_value(revision)?,
                os_value(elapsed)?,
                paused,
            )?;
            let (label, receipt, published) = match result {
                CommandOutcome::Applied(receipt) => ("applied", receipt, true),
                CommandOutcome::Replayed(receipt) => ("replayed", receipt, false),
            };
            return writeln!(output,
                r#"{{"scope":"neutral-registry-bundle-fork-v1","outcome":"{label}","published":{published},"receipt_revision":{},"receipt_ticks":{},"receipt_batch":{}}}"#,
                receipt.revision, receipt.clock_ticks, receipt.batch
            ).map_err(debug);
        }
        [operation, registry, map, rest @ ..] if operation == "registry-catalogue" => {
            let kind = optional_registry_kind(rest)?;
            let registry = PlaceRegistry::open(Path::new(registry))?;
            let map = AdmissionMap::open_file(Path::new(map)).map_err(debug)?;
            let rows = registry.bind(&map)?;
            writeln!(output, "SM-NEUTRAL-PLACE-REGISTRY-CATALOGUE-V1").map_err(debug)?;
            return describe_registry_rows(&mut output, rows, kind).map_err(debug);
        }
        [operation, reference] if operation == "preview-limits" => {
            let plan = read_limit_plan(input)?;
            let map = AdmissionMap::preview_reviewed_limits(Path::new(reference), &plan)
                .map_err(debug)?;
            writeln!(output, "mode\tpreview-not-written").map_err(debug)?;
            return describe_catalogue(&mut output, &map, None).map_err(debug);
        }
        [operation, live, reference] if operation == "apply-limits" => {
            let plan = read_limit_plan(input)?;
            let map =
                AdmissionMap::apply_reviewed_limits(Path::new(live), Path::new(reference), &plan)
                    .map_err(debug)?;
            writeln!(output, "mode\tapplied-or-unchanged").map_err(debug)?;
            return describe_catalogue(&mut output, &map, None).map_err(debug);
        }
        [operation, file]
            if operation == "catalogue-named" || operation == "clock-catalogue-named" =>
        {
            let aliases = admission_named::read(input)?;
            let path = Path::new(file);
            let (map, revision) = if operation == "catalogue-named" {
                (AdmissionMap::open_file(path).map_err(debug)?, None)
            } else {
                let status = ClockedAdmissionMap::open(path)
                    .map_err(debug)?
                    .status()
                    .map_err(debug)?;
                (status.map, Some(status.revision))
            };
            return describe_named_catalogue(&mut output, &map, revision, &aliases);
        }
        [operation, file] if operation == "catalogue" => {
            let map = AdmissionMap::open_file(Path::new(file)).map_err(debug)?;
            return describe_catalogue(&mut output, &map, None).map_err(debug);
        }
        [operation, file, threshold] if operation == "report" || operation == "clock-report" => {
            let path = Path::new(file);
            let map = if operation == "report" {
                AdmissionMap::open_file(path).map_err(debug)?
            } else {
                ClockedAdmissionMap::open(path)
                    .map_err(debug)?
                    .status()
                    .map_err(debug)?
                    .map
            };
            return describe_report(&mut output, &map, os_value(threshold)?);
        }
        [operation, file, place, slot] if operation == "age" => {
            let map = AdmissionMap::open_file(Path::new(file)).map_err(debug)?;
            let age = map
                .waiting_age(os_value(slot)?, os_value(place)?)
                .map_err(debug)?;
            return match age {
                Some(seconds) => writeln!(output, "age\t{seconds}"),
                None => writeln!(output, "age\tabsent"),
            }
            .map_err(debug);
        }
        [operation, raw_ttl] if operation == "clock-preflight" => {
            let ttl: u32 = canonical_unsigned(raw_ttl.to_str().ok_or("invalid TTL")?)?;
            let saved = read_projection(input)?;
            let map = AdmissionMap::from_snapshot(&saved).map_err(debug)?;
            let (origin, payload) =
                ClockedAdmissionMap::preflight_phase(map, ttl).map_err(debug)?;
            let (version, exact_origin) = if origin.fract() == 0.0 {
                (1, String::new())
            } else {
                (
                    2,
                    format!(r#","origin_seconds_f64_be":"{:016x}""#, origin.to_bits()),
                )
            };
            return writeln!(
                output,
                r#"{{"scope":"neutral-clocked-admission-preflight-v{version}","origin_seconds":{origin}{exact_origin},"ttl_seconds":{ttl},"residents":{},"places":{},"waiting":{},"phase_payload_bytes":{payload},"advanced":false,"published":false}}"#,
                saved.positions.len(),
                saved.places.len(),
                saved.places.iter().map(|place| place.waiting.len()).sum::<usize>(),
            )
            .map_err(debug);
        }
        [operation, source, destination, ttl] if operation == "clock-seed" => {
            let map = ClockedAdmissionMap::from_publication(
                Path::new(source),
                Path::new(destination),
                os_value(ttl)?,
            )
            .map_err(debug)?;
            return describe_clocked(&mut output, &map);
        }
        [operation, file] if operation == "clock-catalogue" => {
            let status = ClockedAdmissionMap::open(Path::new(file))
                .map_err(debug)?
                .status()
                .map_err(debug)?;
            return describe_catalogue(&mut output, &status.map, Some(status.revision))
                .map_err(debug);
        }
        [operation, file] if operation == "clock-status" => {
            let map = ClockedAdmissionMap::open(Path::new(file)).map_err(debug)?;
            return describe_clocked(&mut output, &map);
        }
        [operation, file] if operation == "clock-origin" => {
            let status = ClockedAdmissionMap::open(Path::new(file))
                .map_err(debug)?
                .status()
                .map_err(debug)?;
            return writeln!(
                output,
                r#"{{"scope":"neutral-admission-clock-origin-v1","origin_seconds_f64_be":"{:016x}","committed_seconds_f64_be":"{:016x}","native_ticks":{},"revision":{}}}"#,
                status.origin_seconds.to_bits(),
                status.committed_seconds.to_bits(),
                status.ticks,
                status.revision,
            )
            .map_err(debug);
        }
        [operation, file, limit] if operation == "clock-observation" => {
            let limit = os_value::<usize>(limit)?;
            let (bytes, _) = simumonde_core::command_checkpoint::read_published_v2(Path::new(file))
                .map_err(debug)?;
            let frame = ClockedAdmissionMap::inspect_positions(&bytes, limit).map_err(debug)?;
            return frame.write_to(&mut output).map_err(debug);
        }
        [operation, left, right] if operation == "clock-compare" => {
            let comparison =
                ClockedAdmissionMap::compare(Path::new(left), Path::new(right)).map_err(debug)?;
            let execution = comparison.publication.execution;
            writeln!(
                output,
                "SM-NEUTRAL-CLOCKED-MAP-COMPARISON-V1\nleft\t{}\t{}\nright\t{}\t{}\npublication-bytes\t{}\nexecution-state\t{}\nclock-frontier\t{}\nclock-diagnostics\t{}\nmap-section\t{}\ncatalogue\t{}\nttl\t{}",
                execution.left_revision, comparison.left_ticks,
                execution.right_revision, comparison.right_ticks,
                relation(comparison.publication.same_publication_bytes),
                relation(execution.same_execution_state),
                relation(execution.same_clock_frontier),
                relation(execution.same_clock_diagnostics),
                relation(execution.same_sections),
                relation(comparison.same_catalogue),
                relation(comparison.same_ttl),
            ).map_err(debug)?;
            return Ok(());
        }
        [operation, file] if operation == "clock-receipts" => {
            return describe_receipts(Path::new(file), input, &mut output);
        }
        [operation, file, key, revision, place, value]
            if operation == "clock-limit" || operation == "clock-limit-receipt" =>
        {
            let key = key.to_str().ok_or("invalid key")?;
            let revision = os_value(revision)?;
            let place = os_value(place)?;
            let limit = if value == "reset" {
                None
            } else {
                Some(os_value(value)?)
            };
            let file = Path::new(file);
            if operation == "clock-limit-receipt" {
                return describe_edit_lookup(
                    file,
                    ClockedAdmissionEditQuery {
                        key,
                        expected_revision: revision,
                        edit: ClockedAdmissionEdit::Limit { place, limit },
                    },
                    &mut output,
                );
            }
            let mut map = ClockedAdmissionMap::open(file).map_err(debug)?;
            let receipt = map.edit_limit(key, revision, place, limit).map_err(debug)?;
            let (action, receipt) = match receipt {
                CommandOutcome::Applied(receipt) => ("applied", receipt),
                CommandOutcome::Replayed(receipt) => ("replayed", receipt),
            };
            return writeln!(
                output,
                "limit-receipt\t{action}\t{}\t{}",
                receipt.revision, receipt.clock_ticks
            )
            .map_err(debug);
        }
        [operation, file, key, revision, slot]
            if operation == "clock-cancel" || operation == "clock-cancel-receipt" =>
        {
            let key = key.to_str().ok_or("invalid key")?;
            let revision = os_value(revision)?;
            let slot = os_value(slot)?;
            let file = Path::new(file);
            if operation == "clock-cancel-receipt" {
                return describe_edit_lookup(
                    file,
                    ClockedAdmissionEditQuery {
                        key,
                        expected_revision: revision,
                        edit: ClockedAdmissionEdit::Cancel { slot },
                    },
                    &mut output,
                );
            }
            let mut map = ClockedAdmissionMap::open(file).map_err(debug)?;
            let receipt = map.cancel_waits(key, revision, slot).map_err(debug)?;
            let (action, receipt) = match receipt {
                CommandOutcome::Applied(receipt) => ("applied", receipt),
                CommandOutcome::Replayed(receipt) => ("replayed", receipt),
            };
            return writeln!(
                output,
                "cancel-receipt\t{action}\t{}\t{}",
                receipt.revision, receipt.clock_ticks
            )
            .map_err(debug);
        }
        [operation, file, key, revision, slot, x, y]
            if operation == "clock-attempt" || operation == "clock-attempt-receipt" =>
        {
            let key = key.to_str().ok_or("invalid key")?;
            let revision = os_value(revision)?;
            let slot = os_value(slot)?;
            let target = ClockedAdmissionTarget::from_eighths(
                coordinate_eighths(x.to_str().ok_or("invalid X")?)?,
                coordinate_eighths(y.to_str().ok_or("invalid Y")?)?,
            )
            .map_err(debug)?;
            let file = Path::new(file);
            if operation == "clock-attempt-receipt" {
                return describe_edit_lookup(
                    file,
                    ClockedAdmissionEditQuery {
                        key,
                        expected_revision: revision,
                        edit: ClockedAdmissionEdit::Attempt { slot, target },
                    },
                    &mut output,
                );
            }
            let mut map = ClockedAdmissionMap::open(file).map_err(debug)?;
            let receipt = map.attempt(key, revision, slot, target).map_err(debug)?;
            let (action, receipt) = match receipt {
                CommandOutcome::Applied(receipt) => ("applied", receipt),
                CommandOutcome::Replayed(receipt) => ("replayed", receipt),
            };
            return writeln!(
                output,
                "attempt-receipt\t{action}\t{}\t{}",
                receipt.revision, receipt.clock_ticks
            )
            .map_err(debug);
        }
        [operation, file, key, revision, elapsed, mode]
            if operation == "clock-advance" || operation == "clock-preview" =>
        {
            let paused = match mode.to_str() {
                Some("paused") => true,
                Some("running") => false,
                _ => return Err("select running or paused".into()),
            };
            let mut map = ClockedAdmissionMap::open(Path::new(file)).map_err(debug)?;
            if operation == "clock-preview" {
                let plan = map
                    .preview(
                        key.to_str().ok_or("invalid key")?,
                        os_value(revision)?,
                        os_value(elapsed)?,
                        paused,
                    )
                    .map_err(debug)?;
                writeln!(
                    output,
                    "preview\t{}\t{}\t{}\t{}",
                    if plan.would_publish {
                        "fresh"
                    } else {
                        "retained"
                    },
                    plan.receipt.revision,
                    plan.receipt.clock_ticks,
                    plan.receipt.batch,
                )
                .map_err(debug)?;
                return describe_clock_status(&mut output, &plan.status);
            }
            let receipt = map
                .submit(
                    key.to_str().ok_or("invalid key")?,
                    os_value(revision)?,
                    os_value(elapsed)?,
                    paused,
                )
                .map_err(debug)?;
            let (action, receipt) = match receipt {
                CommandOutcome::Applied(receipt) => ("applied", receipt),
                CommandOutcome::Replayed(receipt) => ("replayed", receipt),
            };
            writeln!(
                output,
                "receipt\t{action}\t{}\t{}\t{}",
                receipt.revision, receipt.clock_ticks, receipt.batch
            )
            .map_err(debug)?;
            return describe_clocked(&mut output, &map);
        }
        [operation, file, stage] if operation == "clock-recovery-check" => {
            let inspection =
                ClockedAdmissionMap::inspect_recovery(Path::new(file), Path::new(stage))
                    .map_err(debug)?;
            return writeln!(
                output,
                "scope\tneutral-clocked-admission-map-recovery\ncommitted\t{}\nstaging\t{}",
                recovery_kind(inspection.committed),
                recovery_kind(inspection.staging)
            )
            .map_err(debug);
        }
        [operation, file, destination] if operation == "clock-backup" => {
            ClockedAdmissionMap::backup(Path::new(file), Path::new(destination)).map_err(debug)?;
            return writeln!(
                output,
                "scope\tneutral-clocked-admission-map-backup\ncopied\t1"
            )
            .map_err(debug);
        }
        [operation, file, stage] if operation == "recovery-check" => {
            let inspection =
                AdmissionMap::inspect_recovery(Path::new(file), Path::new(stage)).map_err(debug)?;
            return writeln!(
                output,
                "scope\tneutral-admission-map-recovery\ncommitted\t{}\nstaging\t{}",
                recovery_kind(inspection.committed),
                recovery_kind(inspection.staging)
            )
            .map_err(debug);
        }
        [operation, file, destination] if operation == "backup" => {
            AdmissionMap::backup(Path::new(file), Path::new(destination)).map_err(debug)?;
            return writeln!(output, "scope\tneutral-admission-map-backup\ncopied\t1")
                .map_err(debug);
        }
        [operation, left, right] if operation == "compare" => {
            let exact = AdmissionMap::exact_publications_match(Path::new(left), Path::new(right))
                .map_err(debug)?;
            return writeln!(
                output,
                "scope\tneutral-admission-map-compare\nexact\t{}",
                u8::from(exact)
            )
            .map_err(debug);
        }
        [operation] if operation == "preflight" => {
            let saved = read_projection(input)?;
            let typed = AdmissionMap::from_snapshot(&saved).map_err(debug)?;
            let payload = typed.verified_seed_payload_len().map_err(debug)?;
            return writeln!(
                output,
                r#"{{"scope":"neutral-admission-map-preflight-v1","residents":{},"places":{},"waiting":{},"payload_bytes":{payload},"published":false}}"#,
                saved.positions.len(),
                saved.places.len(),
                saved.places.iter().map(|place| place.waiting.len()).sum::<usize>(),
            )
            .map_err(debug);
        }
        [operation, file] if operation == "seed" => {
            let map = AdmissionMap::from_snapshot(&read_projection(input)?).map_err(debug)?;
            map.create_file(Path::new(file)).map_err(debug)?;
            (map, Outcome::State)
        }
        [operation, file] if operation == "status" => (
            AdmissionMap::open_file(Path::new(file)).map_err(debug)?,
            Outcome::State,
        ),
        [operation, file, place, value] if operation == "set-limit" => {
            let place = os_value(place)?;
            let change = if value == "reset" {
                CapacityChange::Reset { place }
            } else {
                CapacityChange::Set {
                    place,
                    limit: os_value(value)?,
                }
            };
            (
                AdmissionMap::limits_file(Path::new(file), &[change]).map_err(debug)?,
                Outcome::State,
            )
        }
        [operation, file, slot, x, y, now] if operation == "attempt" => {
            let (map, allowed) = AdmissionMap::attempt_file(
                Path::new(file),
                os_value(slot)?,
                [os_value(x)?, os_value(y)?],
                os_value(now)?,
            )
            .map_err(debug)?;
            (map, Outcome::Movement(allowed))
        }
        [operation, file, slot, now] if operation == "cancel" => {
            let (map, places) =
                AdmissionMap::cancel_waits_file(Path::new(file), os_value(slot)?, os_value(now)?)
                    .map_err(debug)?;
            (map, Outcome::Cancelled(places))
        }
        [operation, file, now, ttl] if operation == "prune" => {
            let (map, expired) =
                AdmissionMap::expire_waits_file(Path::new(file), os_value(now)?, os_value(ttl)?)
                    .map_err(debug)?;
            (map, Outcome::Expired(expired))
        }
        _ => return Err(USAGE.to_owned()),
    };
    describe(&mut output, &map, outcome).map_err(debug)
}

fn relation(same: bool) -> &'static str {
    if same { "same" } else { "different" }
}

fn describe_receipts(file: &Path, input: impl Read, out: &mut impl Write) -> Result<(), String> {
    const MAX_QUERY_BYTES: usize = 6 * 1024;
    let mut raw = Vec::new();
    input
        .take((MAX_QUERY_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(debug)?;
    if raw.len() > MAX_QUERY_BYTES
        || !raw.is_ascii()
        || !raw.ends_with(b"\n")
        || raw.contains(&b'\r')
    {
        return Err("invalid receipt query framing".into());
    }
    let mut rows = std::str::from_utf8(&raw).map_err(debug)?.lines();
    if rows.next() != Some("SM-NEUTRAL-CLOCK-RECEIPT-QUERY-V1") {
        return Err("invalid receipt query schema".into());
    }
    let mut queries = Vec::new();
    for row in rows {
        if queries.len() == MAX_CLOCKED_RECEIPT_QUERIES {
            return Err("too many receipt queries".into());
        }
        let mut fields = row.split('\t');
        let Some((key, revision, elapsed, mode)) = fields
            .next()
            .zip(fields.next())
            .zip(fields.next().zip(fields.next()))
            .map(|((a, b), (c, d))| (a, b, c, d))
        else {
            return Err("invalid receipt query row".into());
        };
        if fields.next().is_some() {
            return Err("invalid receipt query row".into());
        }
        queries.push(ClockedAdmissionQuery {
            key,
            expected_revision: canonical_unsigned(revision)?,
            elapsed_ms: canonical_unsigned(elapsed)?,
            paused: match mode {
                "running" => false,
                "paused" => true,
                _ => return Err("select running or paused".into()),
            },
        });
    }
    let batch = ClockedAdmissionMap::check_receipts(file, &queries).map_err(debug)?;
    writeln!(
        out,
        "SM-NEUTRAL-CLOCK-RECEIPTS-V1\t{}\t{}",
        batch.published_revision, batch.clock_ticks
    )
    .map_err(debug)?;
    for (i, check) in batch.checks.into_iter().enumerate() {
        use ClockedExtensionReceiptCheck::{Conflict, Matched, UnknownOrEvicted};
        match check {
            Matched(r) => writeln!(
                out,
                "receipt\t{i}\tmatched\t{}\t{}\t{}",
                r.revision, r.clock_ticks, r.batch
            ),
            Conflict => writeln!(out, "receipt\t{i}\tconflict"),
            UnknownOrEvicted => writeln!(out, "receipt\t{i}\tunknown-or-evicted"),
        }
        .map_err(debug)?;
    }
    Ok(())
}

fn describe_edit_lookup(
    file: &Path,
    query: ClockedAdmissionEditQuery<'_>,
    out: &mut impl Write,
) -> Result<(), String> {
    let report = ClockedAdmissionMap::check_edits(file, &[query]).map_err(debug)?;
    writeln!(
        out,
        "SM-NEUTRAL-CLOCK-EDIT-RECEIPT-V1\t{}\t{}",
        report.published_revision, report.clock_ticks
    )
    .map_err(debug)?;
    match report.checks[0] {
        ClockedSectionEditCheck::Matched(receipt) => writeln!(
            out,
            "matched\t{}\t{}",
            receipt.revision, receipt.clock_ticks
        ),
        ClockedSectionEditCheck::Conflict => writeln!(out, "conflict"),
        ClockedSectionEditCheck::UnknownOrEvicted => writeln!(out, "unknown-or-evicted"),
    }
    .map_err(debug)
}

const MAX_LIMIT_PLAN_BYTES: usize = 1024;

fn read_limit_plan(input: impl Read) -> Result<Vec<CapacityChange>, String> {
    let mut raw = Vec::new();
    input
        .take((MAX_LIMIT_PLAN_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(debug)?;
    if raw.len() > MAX_LIMIT_PLAN_BYTES || !raw.is_ascii() || !raw.ends_with(b"\n") {
        return Err("invalid limit plan framing".into());
    }
    let text = std::str::from_utf8(&raw).map_err(debug)?;
    let mut lines = text.lines();
    if lines.next() != Some("SM-NEUTRAL-LIMIT-PLAN-V1") {
        return Err("invalid limit plan schema".into());
    }
    let mut plan = Vec::new();
    for line in lines {
        if plan.len() == MAX_ADMISSION_PLACES {
            return Err("too many limit plan rows".into());
        }
        let (place, action) = line.split_once('\t').ok_or("invalid limit plan row")?;
        let place = canonical_unsigned(place)?;
        if place >= MAX_ADMISSION_PLACES {
            return Err("limit plan place outside range".into());
        }
        plan.push(if action == "reset" {
            CapacityChange::Reset { place }
        } else {
            CapacityChange::Set {
                place,
                limit: canonical_unsigned(action)?,
            }
        });
    }
    if plan.is_empty() {
        return Err("empty limit plan".into());
    }
    Ok(plan)
}

fn coordinate_eighths(text: &str) -> Result<i32, String> {
    let (negative, text) = text
        .strip_prefix('-')
        .map_or((false, text), |value| (true, value));
    let (integer, fraction) = text
        .split_once('.')
        .map_or((text, None), |(a, b)| (a, Some(b)));
    let whole = canonical_unsigned::<i32>(integer)?;
    let part = match fraction {
        None => 0,
        Some("125") => 1,
        Some("25") => 2,
        Some("375") => 3,
        Some("5") => 4,
        Some("625") => 5,
        Some("75") => 6,
        Some("875") => 7,
        _ => return Err("target must be a canonical multiple of one eighth".into()),
    };
    let value = whole
        .checked_mul(8)
        .and_then(|n| n.checked_add(part))
        .ok_or("coordinate too large")?;
    if negative && value == 0 {
        return Err("negative zero is not a canonical target".into());
    }
    Ok(if negative { -value } else { value })
}

fn canonical_unsigned<T: FromStr>(text: &str) -> Result<T, String> {
    if text.is_empty()
        || (text.len() > 1 && text.starts_with('0'))
        || !text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err("invalid canonical unsigned value".into());
    }
    number(text)
}

fn read_projection(input: impl Read) -> Result<MapSnapshot, String> {
    let mut buffer = String::new();
    input
        .take((MAX_INPUT + 1) as u64)
        .read_to_string(&mut buffer)
        .map_err(debug)?;
    if buffer.len() > MAX_INPUT || !buffer.is_ascii() || !buffer.ends_with('\n') {
        return Err("expected bounded newline-terminated ASCII".into());
    }
    let mut lines = buffer.lines();
    if lines.next() != Some("SM-NEUTRAL-ADMISSION-MAP-V1") {
        return Err("invalid neutral map header".into());
    }
    let now = lines
        .next()
        .and_then(|line| line.strip_prefix("time\t"))
        .ok_or("time row required")?;
    let mut snapshot = MapSnapshot {
        now: number(now)?,
        places: vec![],
        positions: vec![],
    };
    let mut last_wait = None;
    for line in lines {
        let mut row = line.split('\t');
        match row.next() {
            Some("place")
                if snapshot.positions.is_empty()
                    && snapshot.places.len() < MAX_ADMISSION_PLACES =>
            {
                if next::<usize>(&mut row)? != snapshot.places.len() {
                    return Err("place IDs must be consecutive".into());
                }
                snapshot.places.push(PlaceSnapshot {
                    rectangle: Rectangle {
                        x: next(&mut row)?,
                        y: next(&mut row)?,
                        width: next(&mut row)?,
                        height: next(&mut row)?,
                    },
                    default_limit: next(&mut row)?,
                    active_limit: next(&mut row)?,
                    waiting: vec![],
                });
            }
            Some("resident")
                if !snapshot.places.is_empty()
                    && last_wait.is_none()
                    && snapshot.positions.len() < MAX_VENUE_RESIDENTS =>
            {
                if next::<usize>(&mut row)? != snapshot.positions.len() {
                    return Err("resident IDs must be consecutive".into());
                }
                snapshot.positions.push([next(&mut row)?, next(&mut row)?]);
            }
            Some("wait") if !snapshot.positions.is_empty() => {
                let place = next::<usize>(&mut row)?;
                if last_wait.is_some_and(|previous| place < previous) {
                    return Err("wait rows must be grouped by increasing place".into());
                }
                let target = snapshot
                    .places
                    .get_mut(place)
                    .ok_or("unknown waiting place")?;
                if target.waiting.len() >= snapshot.positions.len() {
                    return Err("too many waiting rows for this place".into());
                }
                target.waiting.push(Request {
                    id: next(&mut row)?,
                    first: next(&mut row)?,
                    last: next(&mut row)?,
                });
                last_wait = Some(place);
            }
            _ => return Err("invalid or out-of-order admission row".into()),
        }
        if row.next().is_some() {
            return Err("unexpected extra admission field".into());
        }
    }
    Ok(snapshot)
}

fn describe(out: &mut impl Write, map: &AdmissionMap, outcome: Outcome) -> io::Result<()> {
    let snap = map.snapshot();
    writeln!(out, "scope\tneutral-admission-map")?;
    writeln!(out, "time\t{}", snap.now)?;
    match outcome {
        Outcome::State => {}
        Outcome::Movement(allowed) => writeln!(out, "movement\t{}", u8::from(allowed))?,
        Outcome::Cancelled(places) => {
            for place in places {
                writeln!(out, "cancelled\t{place}")?;
            }
        }
        Outcome::Expired(rows) => {
            for (place, slot) in rows {
                writeln!(out, "expired\t{place}\t{slot}")?;
            }
        }
    }
    for (place, item) in snap.places.iter().enumerate() {
        let load = map.load(place).expect("configured place");
        writeln!(
            out,
            "load\t{place}\t{}\t{}\t{}\t{}",
            load.capacity,
            load.occupants,
            load.over_capacity,
            item.waiting.len()
        )?;
        for entry in &item.waiting {
            writeln!(
                out,
                "wait\t{place}\t{}\t{}\t{}",
                entry.id, entry.first, entry.last
            )?;
        }
    }
    for (slot, [x, y]) in snap.positions.into_iter().enumerate() {
        writeln!(out, "resident\t{slot}\t{x}\t{y}")?;
    }
    Ok(())
}

fn describe_catalogue(
    output: &mut impl Write,
    map: &AdmissionMap,
    revision: Option<u64>,
) -> io::Result<()> {
    writeln!(output, "schema\tSM-NEUTRAL-PLACE-CATALOGUE-V1")?;
    if let Some(revision) = revision {
        writeln!(output, "revision\t{revision}")?;
    }
    writeln!(
        output,
        "columns\tid\tx\ty\twidth\theight\tdefault-limit\tactive-limit"
    )?;
    for place in map.catalogue() {
        let rectangle = place.rectangle;
        writeln!(
            output,
            "place\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            place.id,
            rectangle.x,
            rectangle.y,
            rectangle.width,
            rectangle.height,
            place.default_limit,
            place.active_limit
        )?;
    }
    Ok(())
}

fn describe_named_catalogue(
    output: &mut impl Write,
    map: &AdmissionMap,
    revision: Option<u64>,
    aliases: &[admission_named::Identity],
) -> Result<(), String> {
    let places: Vec<_> = map.catalogue().collect();
    if places.len() != aliases.len()
        || places.iter().zip(aliases).any(|(place, alias)| {
            let r = place.rectangle;
            [r.x, r.y, r.width, r.height].map(f64::to_bits) != alias.geometry
                || place.default_limit != alias.default_limit
        })
    {
        return Err("caller aliases do not match the saved geometry and defaults".into());
    }
    writeln!(output, "schema\tSM-NEUTRAL-NAMED-CATALOGUE-V1").map_err(debug)?;
    writeln!(output, "identity\tcaller-alias-not-saved").map_err(debug)?;
    if let Some(revision) = revision {
        writeln!(output, "revision\t{revision}").map_err(debug)?;
    }
    writeln!(
        output,
        "columns\tid\talias\tx\ty\twidth\theight\tdefault-limit\tactive-limit"
    )
    .map_err(debug)?;
    for (place, alias) in places.iter().zip(aliases) {
        let r = place.rectangle;
        writeln!(
            output,
            "place\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            place.id,
            alias.label,
            r.x,
            r.y,
            r.width,
            r.height,
            place.default_limit,
            place.active_limit
        )
        .map_err(debug)?;
    }
    Ok(())
}

fn optional_registry_kind(rest: &[OsString]) -> Result<Option<&str>, String> {
    match rest {
        [] => Ok(None),
        [kind] => kind
            .to_str()
            .filter(|value| place_registry::identifier(value))
            .map(Some)
            .ok_or("invalid registry kind selection".into()),
        _ => Err(USAGE.to_owned()),
    }
}

fn describe_registry_rows(
    output: &mut impl Write,
    rows: Vec<(&place_registry::Place, Option<u32>)>,
    kind: Option<&str>,
) -> io::Result<()> {
    for (place, limit) in rows {
        if kind.is_some_and(|kind| kind != place.kind) {
            continue;
        }
        let [x, y, w, h] = place.geometry;
        let limit = limit.map_or_else(|| "none".into(), |limit| limit.to_string());
        writeln!(
            output,
            "place\t{}\t{}\t{x}\t{y}\t{w}\t{h}\t{limit}",
            place.id, place.kind
        )?;
    }
    Ok(())
}

fn describe_clocked(out: &mut impl Write, map: &ClockedAdmissionMap) -> Result<(), String> {
    describe_clock_status(out, &map.status().map_err(debug)?)
}

fn describe_clock_status(
    out: &mut impl Write,
    status: &ClockedAdmissionStatus,
) -> Result<(), String> {
    writeln!(
        out,
        "scope\tneutral-clocked-admission-map\nclock\t{}\t{}\t{}\t{}",
        status.revision, status.ticks, status.debt_ms, status.ttl_seconds
    )
    .map_err(debug)?;
    describe(out, &status.map, Outcome::State).map_err(debug)
}

fn describe_report(out: &mut impl Write, map: &AdmissionMap, threshold: f64) -> Result<(), String> {
    let report = map.waiting_report(threshold).map_err(debug)?;
    writeln!(out, "scope\tneutral-admission-waiting-report").map_err(debug)?;
    for item in report {
        let w = item.waiting;
        writeln!(
            out,
            "waiting\t{}\t{}\t{}\t{}\t{}\t{}",
            item.place, w.waiting, w.oldest_seconds, w.mean_seconds, w.overdue, item.available
        )
        .map_err(debug)?;
    }
    Ok(())
}

fn recovery_kind(status: TypedRecoveryFile) -> &'static str {
    match status {
        TypedRecoveryFile::ValidState => "valid-state",
        TypedRecoveryFile::RejectedState => "rejected-state",
        TypedRecoveryFile::UnsupportedV1 => "unsupported-v1",
        TypedRecoveryFile::Missing => "missing",
        TypedRecoveryFile::InvalidEnvelope => "invalid-envelope",
        TypedRecoveryFile::NotRegularFile => "not-regular",
        TypedRecoveryFile::Unreadable => "unreadable",
    }
}

fn next<T: FromStr>(row: &mut std::str::Split<'_, char>) -> Result<T, String> {
    number(row.next().ok_or("missing numeric field")?)
}

fn number<T: FromStr>(text: &str) -> Result<T, String> {
    text.parse().map_err(|_| "invalid numeric field".into())
}

fn os_value<T: FromStr>(value: &OsString) -> Result<T, String> {
    number(value.to_str().ok_or("invalid numeric field")?)
}

fn debug(err: impl std::fmt::Debug) -> String {
    format!("{err:?}")
}
