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
mod server {
    use super::navigation_demo_setup::{DEFAULT_POPULATION, population_arg, setup};
    use simumonde_agents::mobility::{MobilityError, ScheduleError};
    use simumonde_agents::navigation_session::{
        MAX_PREVIEW_BYTES, NavigationCheckpointPreviewError, NavigationSession,
        NavigationSessionError, NavigationSpeed, ObserverDirection, ObserverPosition,
    };
    use simumonde_agents::road::{ROAD_EDGES, ROAD_NODES};
    use simumonde_core::command_receipts::ReceiptError;
    use simumonde_core::command_transaction::{CommandError, CommandOutcome};
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use std::io::{self, BufReader, Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::path::Path;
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

    pub fn run() -> Result<(), String> {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        const USAGE: &str = "Usage: simumonde-navigation-http <demo-session-file> <loopback-port> [--population N] [--road-acceptance-page | --population-acceptance-page | --speed-acceptance-page | --pause-acceptance-page | --operator-console]";
        let [checkpoint, port, options @ ..] = args.as_slice() else {
            return Err(USAGE.into());
        };
        let (options, count) = match options {
            [flag, value, rest @ ..] if flag == "--population" => (rest, population_arg(value)?),
            _ => (options, DEFAULT_POPULATION),
        };
        let acceptance_page = match options {
            [] => None,
            [flag] if flag == "--road-acceptance-page" => Some(AcceptancePage::Road),
            [flag] if flag == "--population-acceptance-page" => Some(AcceptancePage::Population),
            [flag] if flag == "--speed-acceptance-page" => Some(AcceptancePage::Speed),
            [flag] if flag == "--pause-acceptance-page" => Some(AcceptancePage::Pause),
            [flag] if flag == "--operator-console" => Some(AcceptancePage::Console),
            _ => return Err(USAGE.into()),
        };
        let port = port
            .to_str()
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or("invalid port")?;
        let (setup, _) = setup(count)?;
        let mut session = NavigationSession::open(Path::new(checkpoint), setup)
            .map_err(|e| format!("cannot open navigation session: {e:?}"))?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| e.to_string())?;
        let address = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .to_string();
        writeln!(io::stdout().lock(), "{address}").map_err(|e| e.to_string())?;
        for stream in listener.incoming() {
            let mut stream = stream.map_err(|e| e.to_string())?;
            if stream.set_write_timeout(Some(TIMEOUT)).is_ok() {
                let read = Deadline {
                    stream: &mut stream,
                    until: Instant::now() + TIMEOUT,
                };
                let response = serve(
                    BufReader::new(read),
                    &address,
                    &mut session,
                    acceptance_page,
                );
                let _ = write_response(&mut stream, response);
            }
        }
        Ok(())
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
        Failure,
        Preview(NavigationCheckpointPreviewError),
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum AcceptancePage {
        Road,
        Population,
        Speed,
        Pause,
        Console,
    }

    fn serve(
        mut io: impl Read,
        host: &str,
        session: &mut NavigationSession,
        acceptance_page: Option<AcceptancePage>,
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

        if route == "/checkpoint-preview" {
            if acceptance_page != Some(AcceptancePage::Console) {
                return Err(Problem::Missing);
            }
            if method != "POST"
                || headers.get("origin") != Some(&format!("http://{host}").as_str())
                || headers.get("content-type") != Some(&PREVIEW_MEDIA)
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
            let info = session
                .preview_checkpoint(&candidate)
                .map_err(Problem::Preview)?;
            return Ok(("application/json", format!(
                r#"{{"matches_current":{},"world_tick":{},"sim_time_s":{},"population":{},"paused":{},"speed":{}}}"#,
                info.matches_current, info.world_tick, info.sim_time_s, info.population,
                info.paused, info.speed.multiplier()
            ).into_bytes()));
        }

        let road_route = route.strip_prefix("/route/");
        let agent_page = route.strip_prefix("/agents/");
        let same_origin_endpoint = (method == "GET"
            && (road_route.is_some()
                || agent_page.is_some()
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
                | "/console",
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

    fn positive_index(input: &str, max: usize) -> Result<usize, Problem> {
        input
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| input.parse().ok())
            .flatten()
            .filter(|value| (1..=max).contains(value))
            .ok_or(Problem::Invalid)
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
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => Err(Problem::Conflict),
            Err(CommandError::Receipt(ReceiptError::InvalidKey)) => Err(Problem::Invalid),
            Err(_) => Err(Problem::Failure),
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
        let rate = match rate {
            "1" => NavigationSpeed::Normal,
            "2" => NavigationSpeed::Double,
            "4" => NavigationSpeed::Quadruple,
            "8" => NavigationSpeed::Octuple,
            _ => return Err(Problem::Invalid),
        };
        match session.set_speed(key, rate) {
            Ok(CommandOutcome::Applied(speed) | CommandOutcome::Replayed(speed)) => Ok((
                "application/json",
                format!(r#"{{"speed":{}}}"#, speed.multiplier()).into_bytes(),
            )),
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
            Err(CommandError::Receipt(ReceiptError::ConflictingPayload)) => Err(Problem::Conflict),
            Err(CommandError::Receipt(ReceiptError::InvalidKey))
            | Err(CommandError::Apply(NavigationSessionError::World(ScheduleError::Mobility(
                MobilityError::Road(_),
            )))) => Err(Problem::Invalid),
            Err(_) => Err(Problem::Failure),
        }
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
