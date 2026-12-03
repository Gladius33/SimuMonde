use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    if args.next().is_none() {
        match command.as_deref().and_then(std::ffi::OsStr::to_str) {
            Some("capabilities") => {
                return match io::stdout()
                    .lock()
                    .write_all(simumonde_medical::capability_record().as_bytes())
                {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(error) => {
                        eprintln!("unable to write capability record: {error}");
                        ExitCode::FAILURE
                    }
                };
            }
            Some("-h" | "--help") => {
                println!("Usage: simumonde-medical capabilities");
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
    }
    eprintln!("Usage: simumonde-medical capabilities");
    ExitCode::from(2)
}
