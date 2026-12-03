use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    if args.next().is_none() {
        match command.as_deref().and_then(std::ffi::OsStr::to_str) {
            Some("capabilities") => return emit(&simumonde_medical::capability_record()),
            Some("fixture") => {
                let subject = simumonde_medical::subject::BUILTIN_ADULT.id();
                return emit(&format!(
                    "schema=1\nsubject={subject}\nkind=fictional-adult\n"
                ));
            }
            Some("-h" | "--help") => {
                println!("Usage: simumonde-medical <capabilities|fixture>");
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
    }
    eprintln!("Usage: simumonde-medical <capabilities|fixture>");
    ExitCode::from(2)
}

fn emit(record: &str) -> ExitCode {
    match io::stdout().lock().write_all(record.as_bytes()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("unable to write record: {error}");
            ExitCode::FAILURE
        }
    }
}
