use crate::{osp_local, sbml_local};
use simumonde_pulse_api_probe::cross_inert_reference::{MAX_INPUT, SCOPE, parse, reconcile};
use std::{ffi::OsString, fmt::Write as _, io::Read as _};

pub fn serve(args: &[OsString], check: bool) -> Result<String, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "shared-request-read-failed")?;
    let case = parse(&raw).ok_or("unsupported-shared-numerical-request")?;
    if check {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(format!(
            "simumonde-cross-inert-preflight-v1\t{SCOPE}\tnot-executed\t42\n"
        ));
    }
    if args.len() != 8 {
        return Err("expected-two-explicit-four-path-native-configurations");
    }
    let (osp_args, road_args) = args.split_at(4);
    let osp = osp_local::read_native(osp_args, case.pair)?;
    let run_road = |arm| {
        let request = case.road_request(arm).ok_or("unavailable-shared-arm")?;
        sbml_local::read_native(road_args, request.as_bytes()).map(|(_, rows)| rows)
    };
    let (reference, alternative) = (run_road(0)?, run_road(1)?);
    let rows = reconcile(case, &osp, [&reference, &alternative])
        .ok_or("shared-coordinate-verification-rejected")?;
    let mut out = format!(
        "simumonde-cross-inert-result-v1\t{SCOPE}\tospsuite-12.4.5\tlibroadrunner-2.11.0\n"
    );
    out.push_str("columns\tcoordinate-milli-dimensionless\tosp-reference\troad-reference\tanalytic-reference\tosp-alternative\troad-alternative\tanalytic-alternative\n");
    for row in rows {
        writeln!(
            &mut out,
            "sample\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            row.coordinate_milli,
            row.osp[0],
            row.road[0],
            row.analytic[0],
            row.osp[1],
            row.road[1],
            row.analytic[1]
        )
        .unwrap();
    }
    out.push_str("complete\t42\tno-receiver-mapping-no-state-coupling-no-clinical-validation\n");
    Ok(out)
}
