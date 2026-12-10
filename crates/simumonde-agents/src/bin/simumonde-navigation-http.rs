//! Loopback-only, single-writer transport for the native navigation demo.
#[cfg(feature = "navigation")]
fn main() -> std::process::ExitCode {
    if let Err(error) = server::run() {
        eprintln!("{error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(not(feature = "navigation"))]
fn main() -> std::process::ExitCode {
    eprintln!("simumonde-navigation-http requires the navigation feature");
    std::process::ExitCode::FAILURE
}

#[cfg(feature = "navigation")]
#[path = "support/navigation_demo_setup.rs"]
mod navigation_demo_setup;

#[cfg(feature = "navigation")]
#[path = "support/navigation_render_stream.rs"]
mod navigation_render_stream;

#[cfg(feature = "navigation")]
mod server {
    use super::navigation_demo_setup::{DEFAULT_POPULATION, population_arg, setup};
    use super::navigation_render_stream::{self, RenderHistory};
    use simumonde_agents::mobility::{MobilityError, ScheduleError};
    use simumonde_agents::mobility_observation::VISIBLE_FRAME_LIMIT;
    use simumonde_agents::navigation_session::{
        MAX_PREVIEW_BYTES, MaintenanceStatus, NavigationCheckpointPreviewError, NavigationSession,
        NavigationSessionError, NavigationSpeed, ObserverDirection, ObserverPosition,
    };
    use simumonde_agents::road::{ROAD_EDGES, ROAD_NODES};
    use simumonde_core::command_checkpoint::CheckpointError;
    use simumonde_core::command_receipts::ReceiptError;
    use simumonde_core::command_transaction::{CommandError, CommandOutcome};
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use std::io::{self, BufReader, Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    const HEADER_LIMIT: usize = 4096;
    const BODY_LIMIT: usize = 256;
    const AGENT_PAGE_LIMIT: usize = 64;
    const TIMEOUT: Duration = Duration::from_secs(2);
    const COMMAND_MEDIA: &str = "application/vnd.simumonde.navigation-command";
    const WEATHER_MEDIA: &str = "application/vnd.simumonde.weather-command";
    const PAUSE_MEDIA: &str = "application/vnd.simumonde.pause-command";
    const SPEED_MEDIA: &str = "application/vnd.simumonde.speed-command";
    const ROAD_MEDIA: &str = "application/vnd.simumonde.road-command";
    const SAVE_MEDIA: &str = "application/vnd.simumonde.save-command";
    const OBSERVER_MEDIA: &str = "application/vnd.simumonde.observer-command";
    const FRAME_MEDIA: &str = "application/vnd.simumonde.observation-frame";
    const EXPORT_REQUEST_MEDIA: &str = "application/vnd.simumonde.checkpoint-export";
    const CHECKPOINT_MEDIA: &str = "application/vnd.simumonde.navigation-checkpoint";
    const EXPORT_REQUEST: &[u8] = b"published";
    const PREVIEW_MEDIA: &str = "application/vnd.simumonde.checkpoint-preview";
    const FORK_MEDIA: &str = "application/vnd.simumonde.checkpoint-fork";
    const RESTORED_NAME: &str = "simumonde-restored-session.bin";
    const NEW_SESSION_MEDIA: &str = "application/vnd.simumonde.new-navigation-session";
    const PAIRED_OBSERVE_MEDIA: &str = "application/vnd.simumonde.paired-market-observe";
    const MAINTENANCE_MEDIA: &str = "application/vnd.simumonde.maintenance-command";
    const EXACT_STEP_RECEIPT_MEDIA: &str = "application/vnd.simumonde.exact-step-receipt";
    const EXACT_STEP_MEDIA: &str = "application/vnd.simumonde.exact-step-command";
    const PAIRED_SUPPORT: bool = cfg!(all(
        feature = "economy",
        feature = "behavior",
        feature = "social"
    ));
    const NEW_NAMES: [&str; 2] = ["simumonde-new-250.bin", "simumonde-new-1000.bin"];

    pub fn run() -> Result<(), String> {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        const USAGE: &str = "Usage: simumonde-navigation-http <demo-session-file> <loopback-port> [--population N] [--road-acceptance-page | --population-acceptance-page | --speed-acceptance-page | --pause-acceptance-page | --renderer-observer | --farm-mod-preview | --operator-console [--allow-new-sessions] [--observe-paired-market FILE]]";
        let [checkpoint, port, options @ ..] = args.as_slice() else {
            return Err(USAGE.into());
        };
        let (options, count) = match options {
            [flag, value, rest @ ..] if flag == "--population" => (rest, population_arg(value)?),
            _ => (options, DEFAULT_POPULATION),
        };
        let (options, paired_path) = match options {
            [prefix @ .., flag, value]
                if flag == "--observe-paired-market"
                    && prefix
                        .first()
                        .is_some_and(|mode| mode == "--operator-console") =>
            {
                if !PAIRED_SUPPORT {
                    return Err(
                        "paired observation requires economy,navigation,behavior,social".into(),
                    );
                }
                (
                    prefix,
                    Some(
                        std::path::absolute(Path::new(value))
                            .map_err(|_| "invalid paired-market observation path")?,
                    ),
                )
            }
            _ => (options, None),
        };
        let allow_new_sessions = matches!(options, [console, new]
            if console == "--operator-console" && new == "--allow-new-sessions");
        let acceptance_page = match options {
            [] => None,
            [flag] if flag == "--road-acceptance-page" => Some(AcceptancePage::Road),
            [flag] if flag == "--population-acceptance-page" => Some(AcceptancePage::Population),
            [flag] if flag == "--speed-acceptance-page" => Some(AcceptancePage::Speed),
            [flag] if flag == "--pause-acceptance-page" => Some(AcceptancePage::Pause),
            [flag] if flag == "--farm-mod-preview" => {
                if !cfg!(feature = "economy") {
                    return Err("farm mod preview requires economy and navigation".into());
                }
                Some(AcceptancePage::FarmModPreview)
            }
            [flag] if flag == "--renderer-observer" => Some(AcceptancePage::Renderer),
            [flag] if flag == "--operator-console" => Some(AcceptancePage::Console),
            [_, _] if allow_new_sessions => Some(AcceptancePage::Console),
            _ => return Err(USAGE.into()),
        };
        let port = port
            .to_str()
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or("invalid port")?;
        let checkpoint = Path::new(checkpoint);
        let fresh = if allow_new_sessions {
            Some(FreshSessions::configure(checkpoint)?)
        } else {
            None
        };
        let (setup, _) = setup(count)?;
        let session = NavigationSession::open(checkpoint, setup)
            .map_err(|e| format!("cannot open navigation session: {e:?}"))?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| e.to_string())?;
        let address = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .to_string();
        writeln!(io::stdout().lock(), "{address}").map_err(|e| e.to_string())?;
        listen(
            listener,
            &address,
            session,
            acceptance_page,
            fresh,
            paired_path,
        )
        .map_err(|e| e.to_string())
    }

    fn listen(
        listener: TcpListener,
        address: &str,
        mut session: NavigationSession,
        acceptance_page: Option<AcceptancePage>,
        mut fresh: Option<FreshSessions>,
        paired_path: Option<PathBuf>,
    ) -> io::Result<()> {
        let mut render_history = RenderHistory::new();
        for stream in listener.incoming() {
            let mut stream = match stream {
                Ok(stream) => stream,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if stream.set_write_timeout(Some(TIMEOUT)).is_ok() {
                let read = Deadline {
                    stream: &mut stream,
                    until: Instant::now() + TIMEOUT,
                };
                let response = serve(
                    BufReader::new(read),
                    address,
                    &mut session,
                    &mut render_history,
                    acceptance_page,
                    fresh.as_mut(),
                    paired_path.as_deref(),
                );
                let _ = write_response(&mut stream, response);
            }
        }
        Ok(())
    }

    struct FreshSessions {
        directory: PathBuf,
        // One independent writer/listener per fixed preset, for this process.
        children: [Option<FreshSession>; 2],
        restored: Option<RestoredSession>,
    }

    struct RestoredSession {
        population: u16,
        candidate: Arc<[u8]>,
        child: FreshSession,
    }

    struct FreshSession {
        address: String,
        thread: std::thread::JoinHandle<()>,
    }

    impl FreshSessions {
        fn configure(active: &Path) -> Result<Self, String> {
            let active_path = std::fs::canonicalize(active)
                .map_err(|_| "cannot resolve the original navigation checkpoint")?;
            let active_name = active.file_name().and_then(std::ffi::OsStr::to_str);
            let parent = active.parent().ok_or("no checkpoint directory")?;
            let directory = std::fs::canonicalize(if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            })
            .map_err(|_| "cannot resolve the checkpoint directory")?;
            for name in [NEW_NAMES[0], NEW_NAMES[1], RESTORED_NAME] {
                if active_name.is_some_and(|active| active.eq_ignore_ascii_case(name))
                    || active_path
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&directory.join(name).to_string_lossy())
                {
                    return Err("new-session slot would alias the active checkpoint".into());
                }
            }
            Ok(Self {
                directory,
                children: [None, None],
                restored: None,
            })
        }

        fn launch(&mut self, choice: &[u8]) -> Result<(u16, &str), Problem> {
            let (index, population) = match choice {
                b"250" => (0, 250),
                b"1000" => (1, 1000),
                _ => return Err(Problem::Invalid),
            };
            if self.children[index].is_none() {
                let path = self.directory.join(NEW_NAMES[index]);
                self.children[index] = Some(FreshSession::start(
                    format!("navigation-{population}"),
                    move || {
                        let (setup, start) = setup(population).map_err(|_| Problem::Failure)?;
                        NavigationSession::create(
                            &path,
                            setup,
                            start.map(f64::from),
                            &[(0, [start[0] + 30.0, start[1]])],
                        )
                        .map_err(creation_problem)
                    },
                )?);
            }
            let child = self.children[index].as_ref().expect("launched preset");
            Ok((population, child.address()?))
        }

        fn launch_restored(
            &mut self,
            current: &NavigationSession,
            bytes: Vec<u8>,
        ) -> Result<(u16, &str), Problem> {
            let candidate: Arc<[u8]> = bytes.into();
            if self.restored.is_none() {
                let prepared = current
                    .prepare_checkpoint_fork(candidate.clone())
                    .map_err(Problem::Preview)?;
                let population = prepared.population();
                let path = self.directory.join(RESTORED_NAME);
                let child = FreshSession::start("navigation-restored".into(), move || {
                    prepared.create(&path).map_err(creation_problem)
                })?;
                self.restored = Some(RestoredSession {
                    population,
                    candidate: candidate.clone(),
                    child,
                });
            }
            let restored = self.restored.as_ref().expect("published restored session");
            if restored.candidate.as_ref() != candidate.as_ref() {
                return Err(Problem::ExistingSession);
            }
            Ok((restored.population, restored.child.address()?))
        }
    }

    impl FreshSession {
        fn start(
            name: String,
            create: impl FnOnce() -> Result<NavigationSession, Problem> + Send + 'static,
        ) -> Result<Self, Problem> {
            let listener =
                TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| Problem::Failure)?;
            let address = listener
                .local_addr()
                .map_err(|_| Problem::Failure)?
                .to_string();
            let (ready, result) = std::sync::mpsc::sync_channel(0);
            let thread = std::thread::Builder::new()
                .name(name)
                .spawn(move || {
                    match create() {
                        Ok(session) => {
                            if ready.send(Ok(address.clone())).is_ok() {
                                // No child can start grandchildren or reuse its
                                // parent's path. It owns this one new checkpoint.
                                let _ = listen(
                                    listener,
                                    &address,
                                    session,
                                    Some(AcceptancePage::Console),
                                    None,
                                    None,
                                );
                            }
                        }
                        Err(problem) => {
                            let _ = ready.send(Err(problem));
                        }
                    }
                })
                .map_err(|_| Problem::Failure)?;
            let address = result.recv().map_err(|_| Problem::Failure)??;
            Ok(Self { address, thread })
        }

        fn address(&self) -> Result<&str, Problem> {
            if self.thread.is_finished() {
                // Leave the independent file untouched. The operator can reopen
                // it explicitly; never re-initialize behind a stale link.
                return Err(Problem::Failure);
            }
            Ok(&self.address)
        }
    }

    fn creation_problem(error: NavigationSessionError) -> Problem {
        use simumonde_core::command_checkpoint::CheckpointError;
        match error {
            NavigationSessionError::Checkpoint(CheckpointError::Io(e))
                if e.kind() == io::ErrorKind::AlreadyExists =>
            {
                Problem::ExistingSession
            }
            _ => Problem::Failure,
        }
    }

    struct Deadline<'a> {
        stream: &'a mut TcpStream,
        until: Instant,
    }

    impl Read for Deadline<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let remaining = self.until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::from(io::ErrorKind::TimedOut));
            }
            self.stream.set_read_timeout(Some(remaining))?;
            self.stream.read(buf)
        }
    }

    #[derive(Clone, Copy)]
    enum Problem {
        Invalid,
        Missing,
        Conflict,
        WriterBusy,
        StaleCheckpoint,
        Failure,
        Preview(NavigationCheckpointPreviewError),
        ExistingSession,
        PairedUnavailable,
        StepChanged,
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum AcceptancePage {
        Road,
        Population,
        Speed,
        Pause,
        Renderer,
        FarmModPreview,
        Console,
    }

    fn serve(
        mut io: impl Read,
        host: &str,
        session: &mut NavigationSession,
        render_history: &mut RenderHistory,
        acceptance_page: Option<AcceptancePage>,
        fresh: Option<&mut FreshSessions>,
        paired_path: Option<&Path>,
    ) -> Result<(&'static str, Vec<u8>), Problem> {
        let mut header = Vec::new();
        while !header.ends_with(b"\r\n\r\n") {
            if header.len() == HEADER_LIMIT {
                return Err(Problem::Invalid);
            }
            let mut byte = [0];
            io.read_exact(&mut byte).map_err(|_| Problem::Invalid)?;
            header.push(byte[0]);
        }
        let text =
            std::str::from_utf8(&header[..header.len() - 4]).map_err(|_| Problem::Invalid)?;
        let mut lines = text.split("\r\n");
        let request = lines.next().ok_or(Problem::Invalid)?;
        let mut parts = request.split(' ');
        let (Some(method), Some(route), Some("HTTP/1.1"), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(Problem::Invalid);
        };

        let mut headers = BTreeMap::new();
        for line in lines {
            let (key, value) = line.split_once(':').ok_or(Problem::Invalid)?;
            if key.is_empty()
                || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || !value
                    .bytes()
                    .all(|b| b == b'\t' || (0x20..=0x7e).contains(&b))
            {
                return Err(Problem::Invalid);
            }
            if headers
                .insert(key.to_ascii_lowercase(), value.trim_ascii())
                .is_some()
            {
                return Err(Problem::Invalid);
            }
        }
        if headers.get("host") != Some(&host)
            || ["transfer-encoding", "expect", "upgrade"]
                .iter()
                .any(|key| headers.contains_key(*key))
        {
            return Err(Problem::Invalid);
        }
        let length = headers
            .get("content-length")
            .map(|value| {
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(Problem::Invalid);
                }
                value.parse::<usize>().map_err(|_| Problem::Invalid)
            })
            .transpose()?;

        if route == "/checkpoint-export" {
            if acceptance_page != Some(AcceptancePage::Console) {
                return Err(Problem::Missing);
            }
            if method != "POST"
                || headers.get("origin") != Some(&format!("http://{host}").as_str())
                || headers.get("content-type") != Some(&EXPORT_REQUEST_MEDIA)
                || length != Some(EXPORT_REQUEST.len())
                || headers
                    .get("sec-fetch-site")
                    .is_some_and(|site| *site != "same-origin")
            {
                return Err(Problem::Invalid);
            }
            let mut request = [0; EXPORT_REQUEST.len()];
            io.read_exact(&mut request).map_err(|_| Problem::Invalid)?;
            if request != EXPORT_REQUEST {
                return Err(Problem::Invalid);
            }
            let exact = session
                .published_checkpoint_bytes()
                .map_err(|_| Problem::Failure)?;
            return Ok((CHECKPOINT_MEDIA, exact));
        }

        if matches!(route, "/checkpoint-preview" | "/checkpoint-fork") {
            let create_fork = route == "/checkpoint-fork";
            let media = if create_fork {
                FORK_MEDIA
            } else {
                PREVIEW_MEDIA
            };
            if acceptance_page != Some(AcceptancePage::Console) || (create_fork && fresh.is_none())
            {
                return Err(Problem::Missing);
            }
            if method != "POST"
                || headers.get("origin") != Some(&format!("http://{host}").as_str())
                || headers.get("content-type") != Some(&media)
                || headers
                    .get("sec-fetch-site")
                    .is_some_and(|site| *site != "same-origin")
            {
                return Err(Problem::Invalid);
            }
            let length = length.filter(|&n| n != 0).ok_or(Problem::Invalid)?;
            if length > MAX_PREVIEW_BYTES {
                return Err(Problem::Preview(NavigationCheckpointPreviewError::TooLarge));
            }
            let mut candidate = vec![0; length];
            io.read_exact(&mut candidate)
                .map_err(|_| Problem::Invalid)?;
            if create_fork {
                let (population, address) = fresh
                    .ok_or(Problem::Missing)?
                    .launch_restored(session, candidate)?;
                return Ok((
                    "application/json",
                    format!(
                        r#"{{"population":{population},"console_url":"http://{address}/console"}}"#
                    )
                    .into_bytes(),
                ));
            }
            let info = session
                .preview_checkpoint(&candidate)
                .map_err(Problem::Preview)?;
            return Ok(("application/json", format!(
                r#"{{"matches_current":{},"world_tick":{},"sim_time_s":{},"population":{},"paused":{},"speed":{}}}"#,
                info.matches_current, info.world_tick, info.sim_time_s, info.population,
                info.paused, info.speed.multiplier()
            ).into_bytes()));
        }

        if route == "/new-session" {
            if acceptance_page != Some(AcceptancePage::Console) {
                return Err(Problem::Missing);
            }
            let expected_origin = format!("http://{host}");
            let external_origin = headers.get("origin").is_some_and(|v| *v != expected_origin);
            let cross_site = headers
                .get("sec-fetch-site")
                .is_some_and(|site| *site != "same-origin");
            if external_origin || cross_site {
                return Err(Problem::Invalid);
            }
            if method == "GET" && length.unwrap_or_default() == 0 {
                let enabled = fresh.is_some();
                return Ok((
                    "application/json",
                    format!(r#"{{"enabled":{enabled}}}"#).into_bytes(),
                ));
            }
            let Some(fresh) = fresh else {
                return Err(Problem::Missing);
            };
            if method != "POST"
                || headers.get("origin") != Some(&expected_origin.as_str())
                || headers.get("content-type") != Some(&NEW_SESSION_MEDIA)
            {
                return Err(Problem::Invalid);
            }
            let count = length
                .filter(|n| matches!(*n, 3 | 4))
                .ok_or(Problem::Invalid)?;
            let mut request = [0; 4];
            io.read_exact(&mut request[..count])
                .map_err(|_| Problem::Invalid)?;
            let (population, address) = fresh.launch(&request[..count])?;
            return Ok((
                "application/json",
                format!(
                    r#"{{"population":{population},"console_url":"http://{address}/console"}}"#
                )
                .into_bytes(),
            ));
        }

        if matches!(
            route,
            "/paired-market-capability" | "/paired-market-observe"
        ) {
            if acceptance_page != Some(AcceptancePage::Console) {
                return Err(Problem::Missing);
            }
            let expected_origin = format!("http://{host}");
            if headers.get("origin").is_some_and(|v| *v != expected_origin)
                || headers
                    .get("sec-fetch-site")
                    .is_some_and(|site| *site != "same-origin")
            {
                return Err(Problem::Invalid);
            }
            if route == "/paired-market-capability" {
                if method != "GET" || length.unwrap_or_default() != 0 {
                    return Err(Problem::Invalid);
                }
                let enabled = paired_path.is_some();
                return Ok((
                    "application/json",
                    format!(r#"{{"enabled":{enabled}}}"#).into_bytes(),
                ));
            }
            let path = paired_path.ok_or(Problem::Missing)?;
            if method != "POST"
                || headers.get("origin") != Some(&expected_origin.as_str())
                || headers.get("content-type") != Some(&PAIRED_OBSERVE_MEDIA)
                || length != Some(EXPORT_REQUEST.len())
            {
                return Err(Problem::Invalid);
            }
            let mut request = [0; EXPORT_REQUEST.len()];
            io.read_exact(&mut request).map_err(|_| Problem::Invalid)?;
            if request != EXPORT_REQUEST {
                return Err(Problem::Invalid);
            }
            return observe_paired_market(path)
                .map(|report| ("application/json", report.into_bytes()))
                .ok_or(Problem::PairedUnavailable);
        }

        if route == "/maintenance" {
            if acceptance_page != Some(AcceptancePage::Console) {
                return Err(Problem::Missing);
            }
            let expected_origin = format!("http://{host}");
            if headers.get("origin").is_some_and(|v| *v != expected_origin)
                || headers
                    .get("sec-fetch-site")
                    .is_some_and(|site| *site != "same-origin")
            {
                return Err(Problem::Invalid);
            }
            if method == "GET" && length.unwrap_or_default() == 0 {
                let info = session.maintenance_status().map_err(|_| Problem::Failure)?;
                return Ok(maintenance_response(info));
            }
            if method != "POST"
                || headers.get("origin") != Some(&expected_origin.as_str())
                || headers.get("content-type") != Some(&MAINTENANCE_MEDIA)
            {
                return Err(Problem::Invalid);
            }
            let length = length
                .filter(|n| (1..=BODY_LIMIT).contains(n))
                .ok_or(Problem::Invalid)?;
            let mut request = vec![0; length];
            io.read_exact(&mut request).map_err(|_| Problem::Invalid)?;
            let request = std::str::from_utf8(&request).map_err(|_| Problem::Invalid)?;
            let mut fields = request.split_ascii_whitespace();
            let (Some(key), Some(action), None) = (fields.next(), fields.next(), fields.next())
            else {
                return Err(Problem::Invalid);
            };
            let close = match action {
                "close" => true,
                "reopen" => false,
                _ => return Err(Problem::Invalid),
            };
            return match session.set_maintenance(key, close) {
                Ok(CommandOutcome::Applied(info) | CommandOutcome::Replayed(info)) => {
                    Ok(maintenance_response(info))
                }
                Err(CommandError::Persist(CheckpointError::WriterBusy)) => Err(Problem::WriterBusy),
                Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                    Err(Problem::StaleCheckpoint)
                }
                Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => {
                    Err(Problem::Conflict)
                }
                Err(CommandError::Receipt(ReceiptError::InvalidKey))
                | Err(CommandError::Apply(NavigationSessionError::InvalidState)) => {
                    Err(Problem::Invalid)
                }
                Err(_) => Err(Problem::Failure),
            };
        }

        if matches!(route, "/exact-step" | "/exact-step-receipt") {
            let receipt_only = route == "/exact-step-receipt";
            let media = if receipt_only {
                EXACT_STEP_RECEIPT_MEDIA
            } else {
                EXACT_STEP_MEDIA
            };
            let refusal = if acceptance_page != Some(AcceptancePage::Console) {
                Some(Problem::Missing)
            } else if method != "POST"
                || headers.get("origin") != Some(&format!("http://{host}").as_str())
                || headers.get("content-type") != Some(&media)
                || headers
                    .get("sec-fetch-site")
                    .is_some_and(|site| *site != "same-origin")
            {
                Some(Problem::Invalid)
            } else {
                None
            };
            if let Some(problem) = refusal {
                // A small request body may already be in flight. Drain it without parsing
                // so a closed socket does not discard the rejection on some platforms.
                if let Some(length) = length.filter(|n| (1..=BODY_LIMIT).contains(n)) {
                    let mut discarded = [0; BODY_LIMIT];
                    let _ = io.read_exact(&mut discarded[..length]);
                }
                return Err(problem);
            }
            let length = length
                .filter(|n| (1..=BODY_LIMIT).contains(n))
                .ok_or(Problem::Invalid)?;
            let mut request = vec![0; length];
            io.read_exact(&mut request).map_err(|_| Problem::Invalid)?;
            let request = std::str::from_utf8(&request).map_err(|_| Problem::Invalid)?;
            let mut fields = request.split_ascii_whitespace();
            let (Some(key), Some(tick), Some(speed), None) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                return Err(Problem::Invalid);
            };
            let tick = tick
                .bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| tick.parse::<u64>().ok())
                .flatten()
                .ok_or(Problem::Invalid)?;
            let multiplier = match speed {
                "1" => 1,
                "2" => 2,
                "4" => 4,
                "8" => 8,
                _ => return Err(Problem::Invalid),
            };
            let speed = NavigationSpeed::from_multiplier(multiplier).ok_or(Problem::Invalid)?;
            if receipt_only {
                return match session.published_exact_step_receipt(key, tick, speed) {
                    Ok(Some(info)) => Ok((
                        "application/json",
                        format!(
                            r#"{{"ticks":{},"world_tick":{}}}"#,
                            info.ticks, info.world_tick
                        )
                        .into_bytes(),
                    )),
                    Ok(None) => Err(Problem::Missing),
                    Err(CommandError::Persist(CheckpointError::WriterBusy)) => {
                        Err(Problem::WriterBusy)
                    }
                    Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                        Err(Problem::StaleCheckpoint)
                    }
                    Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => {
                        Err(Problem::Conflict)
                    }
                    Err(CommandError::Receipt(ReceiptError::InvalidKey)) => Err(Problem::Invalid),
                    Err(_) => Err(Problem::Failure),
                };
            }
            return match session.advance_exact_step(key, tick, speed) {
                Ok(CommandOutcome::Applied(info) | CommandOutcome::Replayed(info)) => Ok((
                    "application/json",
                    format!(
                        r#"{{"ticks":{},"world_tick":{}}}"#,
                        info.ticks, info.world_tick
                    )
                    .into_bytes(),
                )),
                Err(CommandError::Persist(CheckpointError::WriterBusy)) => Err(Problem::WriterBusy),
                Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                    Err(Problem::StaleCheckpoint)
                }
                Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => {
                    Err(Problem::Conflict)
                }
                Err(CommandError::Receipt(ReceiptError::InvalidKey)) => Err(Problem::Invalid),
                Err(CommandError::Apply(NavigationSessionError::ExactStepUnavailable)) => {
                    Err(Problem::StepChanged)
                }
                Err(_) => Err(Problem::Failure),
            };
        }

        let road_route = route.strip_prefix("/route/");
        let agent_page = route.strip_prefix("/agents/");
        let visible_frame = route.strip_prefix("/visible-frame/");
        let visible_stream = route.strip_prefix("/visible-stream/");
        let farm_preview = route.strip_prefix("/farm-yield-preview/");
        let same_origin_endpoint = (method == "GET"
            && (road_route.is_some()
                || agent_page.is_some()
                || visible_frame.is_some()
                || visible_stream.is_some()
                || farm_preview.is_some()
                || matches!(
                    route,
                    "/speed" | "/pause" | "/weather" | "/timing" | "/road-graph" | "/observer"
                )))
            || matches!(
                (method, route),
                (
                    "POST",
                    "/road" | "/speed" | "/pause" | "/resume" | "/weather"
                )
            )
            || (matches!(
                acceptance_page,
                Some(AcceptancePage::Speed | AcceptancePage::Pause | AcceptancePage::Console)
            ) && (method, route) == ("POST", "/advance"))
            || (acceptance_page == Some(AcceptancePage::Console)
                && matches!((method, route), ("POST", "/observer" | "/save")));
        let origin_ok = headers
            .get("origin")
            .is_none_or(|origin| same_origin_endpoint && *origin == format!("http://{host}"));
        if !origin_ok
            && !matches!(
                (method, route),
                (
                    "POST",
                    "/advance"
                        | "/road"
                        | "/speed"
                        | "/pause"
                        | "/resume"
                        | "/weather"
                        | "/observer"
                        | "/save"
                )
            )
        {
            return Err(Problem::Invalid);
        }

        if method == "GET"
            && let Some(page) = agent_page
        {
            if length.unwrap_or_default() != 0 {
                return Err(Problem::Invalid);
            }
            return observe_agents(session, page);
        }

        if method == "GET"
            && let Some(nodes) = road_route
        {
            if length.unwrap_or_default() != 0 {
                return Err(Problem::Invalid);
            }
            let (from, to) = nodes.split_once('/').ok_or(Problem::Invalid)?;
            let info =
                session
                    .observe_road(node(from)?, node(to)?)
                    .map_err(|error| match error {
                        NavigationSessionError::Road(_) => Problem::Invalid,
                        _ => Problem::Failure,
                    })?;
            let edges = info
                .closed_edges
                .iter()
                .map(|(a, b)| format!("[{a},{b}]"))
                .collect::<Vec<_>>()
                .join(",");
            let json = format!(
                r#"{{"world_tick":{},"closed_edges":[{edges}],"route":{:?}}}"#,
                info.world_tick, info.route
            );
            return Ok(("application/json", json.into_bytes()));
        }

        match (method, route) {
            (
                "GET",
                "/road-acceptance"
                | "/road-acceptance?reopen"
                | "/population-acceptance"
                | "/speed-acceptance"
                | "/speed-acceptance?replay"
                | "/pause-acceptance"
                | "/pause-acceptance?resume"
                | "/console"
                | "/renderer-observer"
                | "/farm-mod-preview",
            ) if length.unwrap_or_default() == 0
                && headers
                    .get("sec-fetch-site")
                    .is_none_or(|value| matches!(*value, "none" | "same-origin")) =>
            {
                let page: &[u8] = match (acceptance_page, route) {
                    (
                        Some(AcceptancePage::Road),
                        "/road-acceptance" | "/road-acceptance?reopen",
                    ) => include_bytes!("support/road-acceptance.html"),
                    (Some(AcceptancePage::Population), "/population-acceptance") => {
                        include_bytes!("support/population-acceptance.html")
                    }
                    (
                        Some(AcceptancePage::Speed),
                        "/speed-acceptance" | "/speed-acceptance?replay",
                    ) => include_bytes!("support/speed-acceptance.html"),
                    (
                        Some(AcceptancePage::Pause),
                        "/pause-acceptance" | "/pause-acceptance?resume",
                    ) => include_bytes!("support/pause-acceptance.html"),
                    (
                        Some(AcceptancePage::Renderer | AcceptancePage::Console),
                        "/renderer-observer",
                    ) => {
                        include_bytes!("support/renderer-observer.html")
                    }
                    #[cfg(feature = "economy")]
                    (
                        Some(AcceptancePage::FarmModPreview | AcceptancePage::Console),
                        "/farm-mod-preview",
                    ) => {
                        include_bytes!("support/farm-mod-preview.html")
                    }
                    (Some(AcceptancePage::Console), "/console") => {
                        include_bytes!("support/operator-console.html")
                    }
                    _ => return Err(Problem::Missing),
                };
                Ok(("text/html; charset=utf-8", page.to_vec()))
            }
            ("GET", "/pause") if length.unwrap_or_default() == 0 => {
                let status = session.status().map_err(|_| Problem::Failure)?;
                Ok(("application/json", format!(
                    r#"{{"paused":{},"speed":{},"world_tick":{},"sim_time_s":{},"debt_ms":{}}}"#,
                    status.paused, status.speed.multiplier(), status.frame.tick,
                    status.frame.time_seconds, status.clock.debt_ms,
                ).into_bytes()))
            }
            ("GET", "/pause") => Err(Problem::Invalid),
            ("GET", "/weather") if length.unwrap_or_default() == 0 => {
                let status = session.status().map_err(|_| Problem::Failure)?;
                Ok(weather_response(status.weather))
            }
            ("GET", "/weather") => Err(Problem::Invalid),
            ("GET", "/speed") if length.unwrap_or_default() == 0 => {
                let status = session.status().map_err(|_| Problem::Failure)?;
                Ok((
                    "application/json",
                    format!(
                        r#"{{"speed":{},"world_tick":{},"sim_time_s":{}}}"#,
                        status.speed.multiplier(),
                        status.frame.tick,
                        status.frame.time_seconds,
                    )
                    .into_bytes(),
                ))
            }
            ("GET", "/speed") => Err(Problem::Invalid),
            ("GET", "/observer") if length.unwrap_or_default() == 0 => {
                let info = session.observer_position().map_err(|_| Problem::Failure)?;
                Ok(observer_response(info))
            }
            ("GET", "/observer") => Err(Problem::Invalid),
            ("GET", "/road-graph") if length.unwrap_or_default() == 0 => {
                let nodes = ROAD_NODES.map(|[x, y]| format!("[{x},{y}]")).join(",");
                let edges = ROAD_EDGES.map(|(a, b)| format!("[{a},{b}]")).join(",");
                let json = format!(r#"{{"nodes":[{nodes}],"edges":[{edges}]}}"#);
                Ok(("application/json", json.into_bytes()))
            }
            ("GET", "/road-graph") => Err(Problem::Invalid),
            ("GET", "/timing") if length.unwrap_or_default() == 0 => {
                let stats = session.engine_timing();
                let ms = |value: Option<Duration>| {
                    value.map_or_else(
                        || "null".to_owned(),
                        |value| format!("{:.6}", value.as_secs_f64() * 1000.0),
                    )
                };
                let json = format!(
                    r#"{{"sample_count":{},"sample_limit":{},"p95_ms":{},"p99_ms":{}}}"#,
                    stats.sample_count,
                    stats.sample_limit,
                    ms(stats.p95),
                    ms(stats.p99)
                );
                Ok(("application/json", json.into_bytes()))
            }
            ("GET", "/timing") => Err(Problem::Invalid),
            #[cfg(feature = "economy")]
            ("GET", _) if farm_preview.is_some() => {
                if !matches!(
                    acceptance_page,
                    Some(AcceptancePage::FarmModPreview | AcceptancePage::Console)
                ) {
                    return Err(Problem::Missing);
                }
                if length.unwrap_or_default() != 0 {
                    return Err(Problem::Invalid);
                }
                preview_farm_yield(session, farm_preview.ok_or(Problem::Invalid)?)
            }
            ("GET", _) if visible_stream.is_some() => {
                if let Some(count) = length.filter(|&count| count != 0) {
                    if count <= BODY_LIMIT {
                        let mut discarded = [0; BODY_LIMIT];
                        io.read_exact(&mut discarded[..count])
                            .map_err(|_| Problem::Invalid)?;
                    }
                    return Err(Problem::Invalid);
                }
                let request = visible_stream
                    .and_then(navigation_render_stream::parse)
                    .ok_or(Problem::Invalid)?;
                let frame = session
                    .visible_frame(request.limit)
                    .map_err(|_| Problem::Failure)?;
                let packet = render_history
                    .observe(request, frame)
                    .map_err(|_| Problem::Failure)?;
                Ok(("application/json", packet))
            }
            ("GET", _) if visible_frame.is_some() => {
                if let Some(count) = length.filter(|&count| count != 0) {
                    if count <= BODY_LIMIT {
                        // Consume a bounded malformed body before the response, so
                        // closing with unread bytes does not discard the rejection.
                        let mut discarded = [0; BODY_LIMIT];
                        io.read_exact(&mut discarded[..count])
                            .map_err(|_| Problem::Invalid)?;
                    }
                    return Err(Problem::Invalid);
                }
                let limit =
                    positive_index(visible_frame.ok_or(Problem::Invalid)?, VISIBLE_FRAME_LIMIT)?;
                let projected = session.visible_frame(limit).map_err(|_| Problem::Failure)?;
                let mut frame = Vec::new();
                projected
                    .write_to(&mut frame)
                    .map_err(|_| Problem::Failure)?;
                Ok((FRAME_MEDIA, frame))
            }
            ("GET", "/frame") if length.unwrap_or_default() == 0 => {
                let status = session.status().map_err(|_| Problem::Failure)?;
                let mut frame = Vec::new();
                status
                    .frame
                    .write_to(&mut frame)
                    .map_err(|_| Problem::Failure)?;
                Ok((FRAME_MEDIA, frame))
            }
            ("GET", "/frame") => Err(Problem::Invalid),
            (
                "POST",
                "/advance" | "/road" | "/speed" | "/pause" | "/resume" | "/weather" | "/observer"
                | "/save",
            ) => {
                let media = match route {
                    "/road" => ROAD_MEDIA,
                    "/observer" => OBSERVER_MEDIA,
                    "/save" => SAVE_MEDIA,
                    "/speed" => SPEED_MEDIA,
                    "/weather" => WEATHER_MEDIA,
                    "/pause" | "/resume" => PAUSE_MEDIA,
                    _ => COMMAND_MEDIA,
                };
                if headers.get("content-type") != Some(&media) {
                    return Err(Problem::Invalid);
                }
                let length = length
                    .filter(|n| (1..=BODY_LIMIT).contains(n))
                    .ok_or(Problem::Invalid)?;
                let mut body = [0; BODY_LIMIT];
                io.read_exact(&mut body[..length])
                    .map_err(|_| Problem::Invalid)?;
                let body = std::str::from_utf8(&body[..length]).map_err(|_| Problem::Invalid)?;
                // Drain only the already validated, bounded command before
                // rejecting Origin, to reliably send the error on close.
                if !origin_ok {
                    return Err(Problem::Invalid);
                }
                match route {
                    "/observer" | "/save" => {
                        if acceptance_page != Some(AcceptancePage::Console)
                            || !headers.contains_key("origin")
                        {
                            return Err(Problem::Invalid);
                        }
                        return if route == "/observer" {
                            move_observer(session, body)
                        } else {
                            save_current(session, body)
                        };
                    }
                    "/road" => return edit_road(session, body),
                    "/speed" => return set_speed(session, body),
                    "/weather" => return set_weather(session, body),
                    "/pause" | "/resume" => return set_paused(session, body, route == "/pause"),
                    _ => {}
                }
                let mut fields = body.split_ascii_whitespace();
                let (Some(key), Some(elapsed), None) =
                    (fields.next(), fields.next(), fields.next())
                else {
                    return Err(Problem::Invalid);
                };
                let elapsed = elapsed
                    .bytes()
                    .all(|b| b.is_ascii_digit())
                    .then(|| elapsed.parse::<u16>().ok())
                    .flatten()
                    .filter(|n| *n <= 1000)
                    .ok_or(Problem::Invalid)?;
                match session.advance(key, elapsed) {
                    Ok(CommandOutcome::Applied(result) | CommandOutcome::Replayed(result)) => Ok((
                        "application/json",
                        format!(
                            r#"{{"ticks":{},"world_tick":{}}}"#,
                            result.ticks, result.world_tick
                        )
                        .into_bytes(),
                    )),
                    Err(CommandError::Persist(CheckpointError::WriterBusy)) => {
                        Err(Problem::WriterBusy)
                    }
                    Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                        Err(Problem::StaleCheckpoint)
                    }
                    Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => {
                        Err(Problem::Conflict)
                    }
                    Err(CommandError::Receipt(ReceiptError::InvalidKey)) => Err(Problem::Invalid),
                    Err(_) => Err(Problem::Failure),
                }
            }
            _ => Err(Problem::Missing),
        }
    }

    #[cfg(feature = "economy")]
    fn preview_farm_yield(
        session: &NavigationSession,
        input: &str,
    ) -> Result<(&'static str, Vec<u8>), Problem> {
        use simumonde_agents::work::FarmProduction;

        // Only a bounded scalar leaves the browser. The local manifest and
        // all descriptive text remain in its tab, never server input.
        let (whole, fraction) = input.split_once('.').unwrap_or((input, ""));
        if !matches!(whole, "0" | "1" | "2")
            || input.len() > 24
            || (input.contains('.') && fraction.is_empty())
            || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(Problem::Invalid);
        }
        let factor = input
            .parse::<f64>()
            .ok()
            .filter(|value| (0.5..=2.0).contains(value))
            .ok_or(Problem::Invalid)?;
        let frame = session.status().map_err(|_| Problem::Failure)?.frame;
        let population = frame.agents.len();
        let farmers = u32::try_from(population * 2 / 7).map_err(|_| Problem::Failure)?;
        let projected = |yield_factor| {
            FarmProduction {
                stock: 0,
                produced: 0,
            }
            .periodic(farmers, yield_factor, true)
            .map_err(|_| Problem::Failure)
        };
        let baseline = projected(1.0)?;
        let preview = projected(factor)?;
        let body = format!(
            r#"{{"mode":"detached-periodic-preview","population":{population},"world_tick":{},"farmers":{farmers},"factor":{factor},"baseline":{baseline},"preview":{preview}}}"#,
            frame.tick
        );
        Ok(("application/json", body.into_bytes()))
    }

    fn positive_index(input: &str, max: usize) -> Result<usize, Problem> {
        input
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| input.parse().ok())
            .flatten()
            .filter(|value| (1..=max).contains(value))
            .ok_or(Problem::Invalid)
    }

    fn maintenance_response(info: MaintenanceStatus) -> (&'static str, Vec<u8>) {
        (
            "application/json",
            format!(
                r#"{{"active":{},"changed":{},"capacity":{},"world_tick":{}}}"#,
                info.active, info.changed, info.capacity, info.world_tick
            )
            .into_bytes(),
        )
    }

    fn observe_agents(
        session: &NavigationSession,
        page: &str,
    ) -> Result<(&'static str, Vec<u8>), Problem> {
        let (first, limit) = page.split_once('/').ok_or(Problem::Invalid)?;
        let first = positive_index(
            first,
            usize::from(simumonde_agents::navigation_session::MAX_POPULATION),
        )?;
        let limit = positive_index(limit, AGENT_PAGE_LIMIT)?;
        let status = session.status().map_err(|_| Problem::Failure)?;
        let frame = status.frame;
        let population = frame.agents.len();
        if first > population {
            return Err(Problem::Invalid);
        }
        let end = (first - 1 + limit).min(population);
        let cursor = if end < population {
            (end + 1).to_string()
        } else {
            "null".to_owned()
        };
        let mut json = format!(
            r#"{{"world_tick":{},"population":{population},"first_id":{first},"next_id":{cursor},"agents":["#,
            frame.tick,
        );
        for (i, agent) in frame.agents[first - 1..end].iter().enumerate() {
            if i != 0 {
                json.push(',');
            }
            write!(
                json,
                r#"{{"id":{},"x":{},"y":{},"moving":{},"at_goal":{}}}"#,
                agent.id, agent.x, agent.y, agent.moving, agent.at_goal,
            )
            .map_err(|_| Problem::Failure)?;
        }
        json.push_str("]}");
        Ok(("application/json", json.into_bytes()))
    }

    fn node(input: &str) -> Result<u8, Problem> {
        input
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| input.parse().ok())
            .flatten()
            .ok_or(Problem::Invalid)
    }

    fn set_paused(
        session: &mut NavigationSession,
        body: &str,
        paused: bool,
    ) -> Result<(&'static str, Vec<u8>), Problem> {
        let mut fields = body.split_ascii_whitespace();
        let (Some(key), None) = (fields.next(), fields.next()) else {
            return Err(Problem::Invalid);
        };
        match session.set_paused(key, paused) {
            Ok(CommandOutcome::Applied(paused) | CommandOutcome::Replayed(paused)) => Ok((
                "application/json",
                format!(r#"{{"paused":{paused}}}"#).into_bytes(),
            )),
            Err(CommandError::Persist(CheckpointError::WriterBusy)) => Err(Problem::WriterBusy),
            Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                Err(Problem::StaleCheckpoint)
            }
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => Err(Problem::Conflict),
            Err(CommandError::Receipt(ReceiptError::InvalidKey)) => Err(Problem::Invalid),
            Err(_) => Err(Problem::Failure),
        }
    }

    fn save_current(
        session: &mut NavigationSession,
        body: &str,
    ) -> Result<(&'static str, Vec<u8>), Problem> {
        let mut fields = body.split_ascii_whitespace();
        let (Some(key), None) = (fields.next(), fields.next()) else {
            return Err(Problem::Invalid);
        };
        match session.save_current(key) {
            Ok(CommandOutcome::Applied(tick) | CommandOutcome::Replayed(tick)) => {
                let json = format!(r#"{{"checkpoint_saved":true,"world_tick":{tick}}}"#);
                Ok(("application/json", json.into_bytes()))
            }
            Err(CommandError::Persist(CheckpointError::WriterBusy)) => Err(Problem::WriterBusy),
            Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                Err(Problem::StaleCheckpoint)
            }
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => Err(Problem::Conflict),
            Err(CommandError::Receipt(ReceiptError::InvalidKey)) => Err(Problem::Invalid),
            Err(_) => Err(Problem::Failure),
        }
    }

    fn observer_response(position: ObserverPosition) -> (&'static str, Vec<u8>) {
        let [x, y] = position.point;
        let tick = position.world_tick;
        let json = format!(r#"{{"world_tick":{tick},"x":{x},"y":{y}}}"#);
        ("application/json", json.into_bytes())
    }

    fn move_observer(
        session: &mut NavigationSession,
        body: &str,
    ) -> Result<(&'static str, Vec<u8>), Problem> {
        let mut fields = body.split_ascii_whitespace();
        let (Some(key), Some(direction), None) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(Problem::Invalid);
        };
        let direction = match direction {
            "north" => ObserverDirection::North,
            "east" => ObserverDirection::East,
            "south" => ObserverDirection::South,
            "west" => ObserverDirection::West,
            _ => return Err(Problem::Invalid),
        };
        match session.move_observer(key, direction) {
            Ok(CommandOutcome::Applied(position) | CommandOutcome::Replayed(position)) => {
                Ok(observer_response(position))
            }
            Err(CommandError::Persist(CheckpointError::WriterBusy)) => Err(Problem::WriterBusy),
            Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                Err(Problem::StaleCheckpoint)
            }
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => Err(Problem::Conflict),
            Err(CommandError::Receipt(ReceiptError::InvalidKey)) => Err(Problem::Invalid),
            Err(_) => Err(Problem::Failure),
        }
    }

    fn weather_response(weather: simumonde_agents::mobility::Weather) -> (&'static str, Vec<u8>) {
        (
            "application/json",
            format!(r#"{{"weather":"{}"}}"#, weather.historical_label()).into_bytes(),
        )
    }

    fn set_weather(
        session: &mut NavigationSession,
        body: &str,
    ) -> Result<(&'static str, Vec<u8>), Problem> {
        let mut fields = body.split_ascii_whitespace();
        let (Some(key), Some(weather), None) = (fields.next(), fields.next(), fields.next()) else {
            return Err(Problem::Invalid);
        };
        let weather = weather.parse().map_err(|_| Problem::Invalid)?;
        match session.set_weather(key, weather) {
            Ok(CommandOutcome::Applied(weather) | CommandOutcome::Replayed(weather)) => {
                Ok(weather_response(weather))
            }
            Err(CommandError::Persist(CheckpointError::WriterBusy)) => Err(Problem::WriterBusy),
            Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                Err(Problem::StaleCheckpoint)
            }
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => Err(Problem::Conflict),
            Err(CommandError::Receipt(ReceiptError::InvalidKey)) => Err(Problem::Invalid),
            Err(_) => Err(Problem::Failure),
        }
    }

    fn navigation_rate(token: &str) -> Result<NavigationSpeed, Problem> {
        match token {
            "0.25" => Ok(NavigationSpeed::Quarter),
            "0.5" => Ok(NavigationSpeed::Half),
            "1" => Ok(NavigationSpeed::Normal),
            "2" => Ok(NavigationSpeed::Double),
            "4" => Ok(NavigationSpeed::Quadruple),
            "8" => Ok(NavigationSpeed::Octuple),
            _ => Err(Problem::Invalid),
        }
    }

    fn set_speed(
        session: &mut NavigationSession,
        body: &str,
    ) -> Result<(&'static str, Vec<u8>), Problem> {
        let mut fields = body.split_ascii_whitespace();
        let (Some(key), Some(rate), None) = (fields.next(), fields.next(), fields.next()) else {
            return Err(Problem::Invalid);
        };
        let rate = navigation_rate(rate)?;
        match session.set_speed(key, rate) {
            Ok(CommandOutcome::Applied(speed) | CommandOutcome::Replayed(speed)) => Ok((
                "application/json",
                format!(r#"{{"speed":{}}}"#, speed.multiplier()).into_bytes(),
            )),
            Err(CommandError::Persist(CheckpointError::WriterBusy)) => Err(Problem::WriterBusy),
            Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                Err(Problem::StaleCheckpoint)
            }
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => Err(Problem::Conflict),
            Err(CommandError::Receipt(ReceiptError::InvalidKey)) => Err(Problem::Invalid),
            Err(_) => Err(Problem::Failure),
        }
    }

    fn edit_road(
        session: &mut NavigationSession,
        body: &str,
    ) -> Result<(&'static str, Vec<u8>), Problem> {
        let mut fields = body.split_ascii_whitespace();
        let (Some(key), Some(a), Some(b), Some(action), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(Problem::Invalid);
        };
        let closed = match action {
            "close" => true,
            "open" => false,
            _ => return Err(Problem::Invalid),
        };
        match session.edit_road(key, node(a)?, node(b)?, closed) {
            Ok(CommandOutcome::Applied(result) | CommandOutcome::Replayed(result)) => {
                let json = format!(
                    r#"{{"edge":[{},{}],"closed":{},"changed":{},"replanned":{},"world_tick":{}}}"#,
                    result.endpoints.0,
                    result.endpoints.1,
                    result.closed,
                    result.changed,
                    result.replanned,
                    result.world_tick,
                );
                Ok(("application/json", json.into_bytes()))
            }
            Err(CommandError::Persist(CheckpointError::WriterBusy)) => Err(Problem::WriterBusy),
            Err(CommandError::Persist(CheckpointError::StalePublication)) => {
                Err(Problem::StaleCheckpoint)
            }
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => Err(Problem::Conflict),
            Err(CommandError::Receipt(ReceiptError::InvalidKey))
            | Err(CommandError::Apply(NavigationSessionError::World(ScheduleError::Mobility(
                MobilityError::Road(_),
            )))) => Err(Problem::Invalid),
            Err(_) => Err(Problem::Failure),
        }
    }

    #[cfg(all(feature = "economy", feature = "behavior", feature = "social"))]
    fn observe_paired_market(path: &Path) -> Option<String> {
        use simumonde_agents::food_queue::{FoodMarket, regional_supply::PairedMarketFile};
        // Observe the application's bounded, validated published owner once.
        // Never invoke a separate process or serialize its full typed state.
        let owner = PairedMarketFile::open(path).ok()?;
        let state = owner.snapshot();
        let market = |value: FoodMarket, open| {
            format!(
                r#"{{"open":{open},"stock":"{}","sales":"{}","ledger_seq":"{}"}}"#,
                value.stock, value.sales, value.ledger_seq
            )
        };
        let [central, east] = state.markets;
        let central = market(central, state.policy.central_open);
        let east = market(east, state.policy.east_open);
        Some(format!(
            r#"{{"source":"published_snapshot","last_period":"{}","observed_through":"{}","central":{central},"east":{east}}}"#,
            state.phase.last_period, state.phase.observed_through
        ))
    }

    #[cfg(not(all(feature = "economy", feature = "behavior", feature = "social")))]
    fn observe_paired_market(_: &Path) -> Option<String> {
        None
    }

    fn write_response(
        stream: &mut TcpStream,
        result: Result<(&str, Vec<u8>), Problem>,
    ) -> io::Result<()> {
        let (status, media, body): (&str, &str, &[u8]) = match &result {
            Ok((media, body)) => ("200 OK", media, body),
            Err(Problem::Invalid) => (
                "400 Bad Request",
                "application/json",
                br#"{"error":"invalid navigation request"}"#,
            ),
            Err(Problem::Missing) => (
                "404 Not Found",
                "application/json",
                br#"{"error":"not found"}"#,
            ),
            Err(Problem::Conflict) => (
                "409 Conflict",
                "application/json",
                br#"{"error":"receipt conflict"}"#,
            ),
            Err(Problem::WriterBusy) => (
                "409 Conflict",
                "application/json",
                br#"{"error":"checkpoint writer busy"}"#,
            ),
            Err(Problem::StaleCheckpoint) => (
                "409 Conflict",
                "application/json",
                br#"{"error":"checkpoint changed; reopen before writing"}"#,
            ),
            Err(Problem::StepChanged) => (
                "409 Conflict",
                "application/json",
                br#"{"error":"exact step requires the observed clock/rate, unpaused owner and zero debt"}"#,
            ),
            Err(Problem::PairedUnavailable) => (
                "503 Service Unavailable",
                "application/json",
                br#"{"error":"paired snapshot unavailable"}"#,
            ),
            Err(Problem::ExistingSession) => (
                "409 Conflict",
                "application/json",
                br#"{"error":"new session checkpoint already exists"}"#,
            ),
            Err(Problem::Failure) => (
                "500 Internal Server Error",
                "application/json",
                br#"{"error":"navigation operation failed"}"#,
            ),
            Err(Problem::Preview(error)) => match error {
                NavigationCheckpointPreviewError::TooLarge => (
                    "413 Content Too Large",
                    "application/json",
                    br#"{"error":"too_large"}"#,
                ),
                NavigationCheckpointPreviewError::Envelope => (
                    "422 Unprocessable Content",
                    "application/json",
                    br#"{"error":"invalid_envelope"}"#,
                ),
                NavigationCheckpointPreviewError::IncompatibleState => (
                    "422 Unprocessable Content",
                    "application/json",
                    br#"{"error":"incompatible_state"}"#,
                ),
                NavigationCheckpointPreviewError::Receipts => (
                    "422 Unprocessable Content",
                    "application/json",
                    br#"{"error":"invalid_receipts"}"#,
                ),
            },
        };
        let extra = match media {
            "text/html; charset=utf-8" => {
                "Content-Security-Policy: frame-ancestors 'none'\r\nCache-Control: no-store\r\n"
            }
            CHECKPOINT_MEDIA => concat!(
                "Content-Disposition: attachment; filename=\"simumonde-navigation.bin\"\r\n",
                "Cache-Control: no-store\r\n",
                "Cross-Origin-Resource-Policy: same-origin\r\n",
                "X-Content-Type-Options: nosniff\r\n",
            ),
            "application/json" => "Cache-Control: no-store\r\n",
            _ => "",
        };
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: {media}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n",
            body.len()
        )?;
        stream.write_all(body)
    }
}
