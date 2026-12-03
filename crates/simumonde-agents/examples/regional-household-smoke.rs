//! Reproducible CPU-only joined Central workload and disk equivalence check.

#[cfg(not(feature = "legacy-full"))]
fn main() {
    eprintln!("regional-household-smoke requires the legacy-full feature");
    std::process::exit(2);
}

#[cfg(feature = "legacy-full")]
mod enabled {
    use simumonde_agents::mobility::RegionalHouseholdScenario;
    use std::{fs, path::PathBuf, time::Instant};

    const HALF: usize = 60;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Result<Self, String> {
            for i in 0..64 {
                let path = std::env::temp_dir().join(format!(
                    "simumonde-central-smoke-{}-{i}",
                    std::process::id()
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Ok(Self(path)),
                    Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(err) => return Err(err.to_string()),
                }
            }
            Err("no free private benchmark directory".into())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    pub fn run() -> Result<(), String> {
        let args: Vec<_> = std::env::args().skip(1).collect();
        let count = match args.as_slice() {
            [count] => count
                .parse::<usize>()
                .map_err(|_| "invalid resident count")?,
            _ => return Err("usage: regional-household-smoke RESIDENTS (2..=1000)".into()),
        };
        let fail = |err| format!("{err:?}");
        let tmp = Scratch::new()?;
        let path = tmp.0.join("mid.bin");
        let final_a = tmp.0.join("uninterrupted.bin");
        let final_b = tmp.0.join("resumed.bin");
        let start = Instant::now();
        let mut control = RegionalHouseholdScenario::seed(count, 351).map_err(fail)?;
        let seed_ms = start.elapsed().as_secs_f64() * 1_000.0;
        let start = Instant::now();
        for _ in 0..HALF {
            control.step(0.5, 1.0).map_err(fail)?;
        }
        let first_ms = start.elapsed().as_secs_f64() * 1_000.0;
        let start = Instant::now();
        control.save(&path).map_err(fail)?;
        let save_ms = start.elapsed().as_secs_f64() * 1_000.0;
        let bytes = fs::metadata(&path).map_err(|err| err.to_string())?.len();
        let start = Instant::now();
        let mut resumed = RegionalHouseholdScenario::reopen(&path, count).map_err(fail)?;
        let reopen_ms = start.elapsed().as_secs_f64() * 1_000.0;
        let start = Instant::now();
        for _ in 0..HALF {
            resumed.step(0.5, 1.0).map_err(fail)?;
        }
        let resumed_ms = start.elapsed().as_secs_f64() * 1_000.0;
        let start = Instant::now();
        for _ in 0..HALF {
            control.step(0.5, 1.0).map_err(fail)?;
        }
        let compare_ms = start.elapsed().as_secs_f64() * 1_000.0;
        control.save(&final_a).map_err(fail)?;
        resumed.save(&final_b).map_err(fail)?;
        let final_bytes = fs::read(final_a).map_err(|err| err.to_string())?;
        if final_bytes != fs::read(final_b).map_err(|err| err.to_string())? {
            return Err("joined checkpoint differs from uninterrupted execution".into());
        }
        let digest = final_bytes
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |sum, &byte| {
                (sum ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
            });
        let peak_kib = fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|status| {
                status
                    .lines()
                    .find(|line| line.starts_with("VmHWM:"))
                    .and_then(|line| line.split_whitespace().nth(1))
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "n/a".to_owned());
        let sales = resumed.link().economy().supply.market.sales;
        println!(
            "residents={count} ticks={} seed_ms={seed_ms:.3} first_ms={first_ms:.3} save_ms={save_ms:.3} reopen_ms={reopen_ms:.3} resumed_ms={resumed_ms:.3} control_ms={compare_ms:.3} checkpoint_bytes={bytes} sales={sales} peak_kib={peak_kib} digest={digest:016x}",
            2 * HALF
        );
        Ok(())
    }
}

#[cfg(feature = "legacy-full")]
fn main() {
    if let Err(message) = enabled::run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
