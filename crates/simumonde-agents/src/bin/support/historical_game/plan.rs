//! Bounded explicit decision rows for the offline sender.
use simumonde_agents::{
    decision_transaction::{DecisionPlaces, Place},
    mobility::DecisionFrame,
};
use std::io::Read;

const HEADER: &str = "simumonde-historical-game-plan-v1";
const INVALID: &str = "invalid historical decision row";

pub struct DecisionPlan {
    pub seconds: f64,
    pub speed: f64,
    pub frames: Vec<DecisionFrame>,
}

pub fn read(
    input: impl Read,
    count: usize,
    venue: Place,
    places: &[Place],
) -> Result<DecisionPlan, &'static str> {
    let bound = 128 + count * 96;
    let mut bytes = Vec::new();
    input
        .take((bound + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read historical decisions")?;
    if bytes.len() > bound || !bytes.is_ascii() {
        return Err("historical decisions exceed format bounds");
    }
    let raw = std::str::from_utf8(&bytes).map_err(|_| INVALID)?;
    let mut lines = raw.lines();
    if lines.next() != Some(HEADER) {
        return Err("unsupported historical decision plan");
    }
    let step = lines
        .next()
        .ok_or("missing historical step")?
        .split_ascii_whitespace()
        .collect::<Vec<_>>();
    let ["step", seconds, speed] = step.as_slice() else {
        return Err("invalid historical step");
    };
    let seconds = seconds.parse::<f64>().map_err(|_| INVALID)?;
    let speed = speed.parse::<f64>().map_err(|_| INVALID)?;
    if !seconds.is_finite() || !(0.0 < seconds && seconds <= 0.5) || !(0.25..=8.0).contains(&speed)
    {
        return Err("invalid historical step");
    }

    let select = |name: &str| match name {
        "-" => Ok(None),
        "venue" => Ok(Some(venue)),
        _ => name
            .parse::<usize>()
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| places.get(i).copied())
            .map(Some)
            .ok_or(INVALID),
    };
    let mut frames = Vec::with_capacity(count);
    for expected in 1..=count {
        let line = lines.next().ok_or("missing historical agent decision")?;
        let words = line.split_ascii_whitespace().collect::<Vec<_>>();
        let [
            "agent",
            id,
            work,
            clinic,
            food,
            park,
            market,
            places_bits,
            market_bits,
        ] = words.as_slice()
        else {
            return Err(INVALID);
        };
        if *id != expected.to_string() {
            return Err("historical decisions must follow stable agent order");
        }
        let a = places_bits.parse::<u8>().map_err(|_| INVALID)?;
        let b = market_bits.parse::<u8>().map_err(|_| INVALID)?;
        if a > 7 || b > 15 {
            return Err(INVALID);
        }
        frames.push(DecisionFrame {
            places: DecisionPlaces {
                workplace: select(work)?,
                clinic: select(clinic)?,
                food: select(food)?,
                park: select(park)?.ok_or(INVALID)?,
                has_admission_request: a & 1 != 0,
                alternative_market_exists: a & 2 != 0,
                selected_market_changed: a & 4 != 0,
            },
            current_market: select(market)?.ok_or(INVALID)?,
            market_open: b & 1 != 0,
            market_has_stock: b & 2 != 0,
            market_accessible: b & 4 != 0,
            food_waiting: b & 8 != 0,
        });
    }
    if lines.next().is_some() {
        return Err("unexpected historical agent decision");
    }
    Ok(DecisionPlan {
        seconds,
        speed,
        frames,
    })
}
