//! CPU-only measured scheduled navigation with real disk continuation.
use simumonde_agents::mobility::{MobilityWorld, NavigationCheckpoint};
use simumonde_agents::occupancy::Rectangle;
use simumonde_agents::road::RoadNetwork;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::Instant;

const MAX_AGENTS: usize = 20_000;
const MAX_STEPS: usize = 2_000;
const MAX_AGENT_STEPS: usize = 20_000_000;
const SEED: u32 = 234;
const OBSERVER: [f64; 2] = [1100.0, 740.0];

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> io::Result<Self> {
        for attempt in 0..64 {
            let path = std::env::temp_dir().join(format!(
                "simumonde-navigation-bench-{}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "no free private benchmark directory",
        ))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Digest(u64);

impl Digest {
    fn bytes(&mut self, data: &[u8]) {
        for &byte in data {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn u64(&mut self, value: u64) {
        self.bytes(&value.to_le_bytes());
    }
}

fn digest(snapshot: NavigationCheckpoint) -> u64 {
    let mut digest = Digest(0xcbf2_9ce4_8422_2325);
    digest.u64(u64::from(snapshot.version));
    digest.u64(snapshot.time.to_bits());
    digest.u64(snapshot.tick);
    digest.bytes(&[u8::from(snapshot.paused)]);
    for coordinate in snapshot.observer {
        digest.u64(coordinate.to_bits());
    }
    digest.u64(snapshot.configured_places.len() as u64);
    for (rectangle, limit) in snapshot.configured_places {
        for coordinate in [rectangle.x, rectangle.y, rectangle.width, rectangle.height] {
            digest.u64(coordinate.to_bits());
        }
        digest.u64(u64::from(limit));
    }
    digest.u64(u64::from(snapshot.infrastructure.0.version));
    digest.u64(snapshot.infrastructure.0.closed_edges.len() as u64);
    for (a, b) in snapshot.infrastructure.0.closed_edges {
        digest.bytes(&[a, b]);
    }
    digest.u64(snapshot.infrastructure.1.capacity_overrides.len() as u64);
    for (place, limit) in snapshot.infrastructure.1.capacity_overrides {
        digest.u64(place as u64);
        digest.u64(u64::from(limit));
    }
    digest.u64(snapshot.infrastructure.1.queues.len() as u64);
    for (place, queue) in snapshot.infrastructure.1.queues {
        digest.u64(place as u64);
        digest.u64(queue.len() as u64);
        for request in queue {
            digest.u64(u64::from(request.id));
            digest.u64(request.first.to_bits());
            digest.u64(request.last.to_bits());
        }
    }
    digest.u64(snapshot.agents.len() as u64);
    for agent in snapshot.agents {
        digest.u64(u64::from(agent.id));
        for coordinate in agent.position.into_iter().chain(agent.goal) {
            digest.bytes(&coordinate.to_bits().to_le_bytes());
        }
        digest.u64(agent.last_update.to_bits());
        digest.bytes(&[
            u8::from(agent.moving),
            agent.route_count,
            agent.route_cursor,
        ]);
        digest.bytes(&agent.route_nodes);
    }
    digest.0
}

fn linux_clk_tck() -> Option<u64> {
    let result = Command::new("getconf").arg("CLK_TCK").output().ok()?;
    if !result.status.success() {
        return None;
    }
    let value = std::str::from_utf8(&result.stdout)
        .ok()?
        .trim()
        .parse()
        .ok()?;
    (value > 0).then_some(value)
}

fn linux_cpu_ticks() -> Option<u64> {
    let state = fs::read_to_string("/proc/self/stat").ok()?;
    let (_, tail) = state.rsplit_once(')')?;
    // Tail starts at field 3 (state); user and system time are fields 14/15.
    let mut fields = tail.split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    user.checked_add(fields.next()?.parse().ok()?)
}

fn linux_peak_rss_kib() -> Option<u64> {
    let state = fs::read_to_string("/proc/self/status").ok()?;
    let mut fields = state
        .lines()
        .find(|line| line.starts_with("VmHWM:"))?
        .split_whitespace();
    let value = fields.nth(1)?.parse().ok()?;
    (fields.next()? == "kB").then_some(value)
}

struct Measurements {
    hz: Option<u64>,
    highest_rss_kib: Option<u64>,
}

impl Measurements {
    fn measure<T>(&mut self, phase: &str, work: impl FnOnce() -> T) -> T {
        let cpu_before = linux_cpu_ticks();
        let started = Instant::now();
        let result = work();
        let wall = started.elapsed();
        let cpu =
            cpu_before
                .zip(linux_cpu_ticks())
                .zip(self.hz)
                .and_then(|((before, after), hz)| {
                    after
                        .checked_sub(before)
                        .map(|delta| format!("{:.3}", 1_000.0 * delta as f64 / hz as f64))
                });
        self.highest_rss_kib = self.highest_rss_kib.max(linux_peak_rss_kib());
        let rss = self.highest_rss_kib.map(|kib| kib.to_string());
        println!(
            "{phase}\t{:.3}\t{}\t{}",
            wall.as_secs_f64() * 1000.0,
            cpu.as_deref().unwrap_or("unavailable"),
            rss.as_deref().unwrap_or("unavailable")
        );
        result
    }
}

fn parameters() -> Result<(usize, usize), String> {
    let mut count = 512;
    let mut steps = 120;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--count" => {
                count = args
                    .next()
                    .ok_or("missing --count")?
                    .parse()
                    .map_err(|_| "invalid --count")?
            }
            "--steps" => {
                steps = args
                    .next()
                    .ok_or("missing --steps")?
                    .parse()
                    .map_err(|_| "invalid --steps")?
            }
            "--bench" => {}
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    if !(1..=MAX_AGENTS).contains(&count)
        || !(1..=MAX_STEPS).contains(&steps)
        || count
            .checked_mul(steps)
            .is_none_or(|value| value > MAX_AGENT_STEPS)
    {
        return Err(format!(
            "use --count 1..={MAX_AGENTS}, --steps 1..={MAX_STEPS}, and count × steps ≤ {MAX_AGENT_STEPS}"
        ));
    }
    Ok((count, steps))
}

fn world(count: usize, layout: &[(Rectangle, u32)]) -> MobilityWorld {
    let mut world = MobilityWorld::new(count, SEED, RoadNetwork::default(), layout).unwrap();
    world.set_observer(OBSERVER).unwrap();
    world
}

fn tick(world: &mut MobilityWorld, first: usize, steps: usize) -> usize {
    let mut visited = 0;
    for i in first..first + steps {
        let dt = [0.0625, 0.125, 0.25, 0.5][i % 4];
        visited += world.step(dt, 1.0).unwrap().simulated;
    }
    visited
}

fn run(count: usize, steps: usize) -> io::Result<()> {
    let hz = if cfg!(target_os = "linux") {
        linux_clk_tck()
    } else {
        None
    };
    let mut measurements = Measurements {
        hz,
        highest_rss_kib: None,
    };
    let scratch = Scratch::new()?;
    let path = scratch.0.join("navigation.sm");
    let layout: Vec<_> = (0..64)
        .map(|i| {
            (
                Rectangle {
                    x: 350.0 + f64::from(i % 8) * 205.0,
                    y: 170.0 + f64::from(i / 8) * 175.0,
                    width: 18.0,
                    height: 18.0,
                },
                3,
            )
        })
        .collect();

    println!(
        "agents={count}\tsteps_per_phase={steps}\tplaces={}\tseed={SEED}",
        layout.len()
    );
    println!("phase\twall_ms\tprocess_cpu_ms\tmax_observed_vmhwm_kib");
    let mut original = measurements.measure("setup", || {
        let mut world = world(count, &layout);
        let positions = world.mobility().population();
        let goals: Vec<_> = positions
            .x()
            .iter()
            .zip(positions.y())
            .enumerate()
            .map(|(i, (&x, &y))| {
                let direction = if i % 2 == 0 { 1.0 } else { -1.0 };
                [
                    (x + direction * 270.0).clamp(0.0, 2400.0),
                    (y + 90.0).clamp(0.0, 1600.0),
                ]
            })
            .collect();
        for (slot, goal) in goals.into_iter().enumerate() {
            world.set_goal(slot, goal).unwrap();
        }
        world.set_building_limit(2, 0).unwrap();
        world
    });
    let initial_visits = measurements.measure("initial_ticks", || tick(&mut original, 0, steps));
    let checkpoint_digest = digest(original.navigation_checkpoint());
    measurements
        .measure("save", || original.save_navigation_file(&path))
        .unwrap();
    let file_bytes = fs::metadata(&path)?.len();
    let original_visits =
        measurements.measure("uninterrupted_ticks", || tick(&mut original, steps, steps));
    let expected = digest(original.navigation_checkpoint());
    drop(original);

    let mut resumed = measurements.measure("fresh_receiver", || world(count, &layout));
    measurements
        .measure("restore", || resumed.recover_navigation_file(&path))
        .unwrap();
    assert_eq!(
        digest(resumed.navigation_checkpoint()),
        checkpoint_digest,
        "restored checkpoint changed"
    );
    let resumed_visits = measurements.measure("resumed_ticks", || tick(&mut resumed, steps, steps));
    let actual = digest(resumed.navigation_checkpoint());
    assert_eq!(
        actual, expected,
        "resumed state diverged from uninterrupted state"
    );
    assert_eq!(resumed_visits, original_visits, "scheduled work diverged");
    println!(
        "checkpoint_bytes={file_bytes}\tgrid_logical_bytes={}\tinitial_simulated={initial_visits}\tcontinued_simulated={resumed_visits}",
        resumed.mobility().grid().allocated_bytes()
    );
    println!(
        "checkpoint_digest={checkpoint_digest:016x}\tuninterrupted_digest={expected:016x}\tresumed_digest={actual:016x}"
    );
    Ok(())
}

fn main() -> ExitCode {
    let (count, steps) = match parameters() {
        Ok(values) => values,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    match run(count, steps) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("benchmark failed: {error}");
            ExitCode::FAILURE
        }
    }
}
