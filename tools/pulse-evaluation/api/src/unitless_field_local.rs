use crate::{osp_local, sbml_local};
use simumonde_pulse_api_probe::unitless_field_ledger::{
    MAX_INPUT, MAX_NATIVE, STEPS, field_request, parse, reconcile, source_ledger,
};
use std::{
    ffi::OsString,
    fmt::Write as _,
    io::Read as _,
    process::{Command, Stdio},
    time::Duration,
};

pub fn run(args: &[OsString], check: bool) -> Result<String, &'static str> {
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| "mathematical-ledger-request-read-failed")?;
    let study = parse(&raw).ok_or("unsupported-unitless-ledger-request")?;
    if check {
        if !args.is_empty() {
            return Err("preflight-takes-no-native-paths");
        }
        return Ok(
            "simumonde-unitless-ledger-preflight-v1\tunitless-math-only\t9\t8\tnot-executed\n"
                .into(),
        );
    }
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return Err("experimental-worker-platform-unavailable");
    }
    let [python, helper, source_module, python_lib, field] = args else {
        return Err("expected-four-source-paths-and-one-field-probe");
    };
    let field = osp_local::trusted_path(field, false)?;
    let source_args = [
        python.clone(),
        helper.clone(),
        source_module.clone(),
        python_lib.clone(),
    ];
    let (_, source) = sbml_local::read_native(&source_args, study.sbml_request().as_bytes())?;
    let ledger = source_ledger(study, &source).ok_or("source-ledger-did-not-verify")?;
    let remaining: [f64; STEPS] = source
        .into_iter()
        .map(|s| s.a)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "wrong-verified-source-grid")?;
    let proc = Command::new(&field)
        .env_clear()
        .env("LC_ALL", "C")
        .env("OMP_NUM_THREADS", "1")
        .current_dir(field.parent().ok_or("operator-path-invalid")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "field-probe-unavailable")?;
    let trace = osp_local::bounded_child_for(
        proc,
        field_request(ledger).as_bytes(),
        MAX_NATIVE as u64,
        Duration::from_secs(15),
    )?;
    let verified =
        reconcile(ledger, remaining, &trace).ok_or("field-ledger-reconciliation-failed")?;
    let mut out = "simumonde-unitless-ledger-result-v1\tunitless-math-only\tlibroadrunner-2.11.0\tbiofvm-1.14.2\n".to_string();
    out.push_str("columns\tboundary\tcumulative-trillionths\tsource-remaining\tfield-total\tfield-0\tfield-1\tfield-2\tfield-3\tfield-4\tfield-5\tfield-6\tfield-7\n");
    for row in verified {
        write!(
            &mut out,
            "sample\t{}\t{}\t{}\t{}",
            row.index, row.stock, row.source_remaining, row.field_total
        )
        .unwrap();
        for point in row.field {
            write!(&mut out, "\t{point}").unwrap();
        }
        out.push('\n');
    }
    out.push_str("complete\t9\t72\tend-credit-after-field-step-no-feedback\n");
    Ok(out)
}
