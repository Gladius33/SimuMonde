//! Ephemeral, per-listener stream over the published visible observation only.
use simumonde_agents::mobility_observation::VISIBLE_FRAME_LIMIT;
use simumonde_core::observation_delta::SparseObservation;
use simumonde_core::render_frame::{ObservationFrame, ObservedAgent};
use std::collections::{VecDeque, hash_map::RandomState};
use std::fmt::{self, Write};
use std::hash::BuildHasher;

const RETAINED: usize = 8;
const MAX_REVISION: u64 = 9_007_199_254_740_991;

pub(super) struct Request<'a> {
    pub(super) limit: usize,
    base: Option<(&'a str, u64)>,
}

pub(super) fn parse(text: &str) -> Option<Request<'_>> {
    fn decimal(text: &str, max: u64) -> Option<u64> {
        if text.is_empty()
            || text.starts_with('0')
            || text.len() > 16
            || !text.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        text.parse().ok().filter(|n| (1..=max).contains(n))
    }
    let mut parts = text.split('/');
    let limit = decimal(parts.next()?, VISIBLE_FRAME_LIMIT as u64)? as usize;
    let base = match parts.next() {
        None => None,
        Some(epoch)
            if epoch.len() == 32
                && epoch
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) =>
        {
            Some((epoch, decimal(parts.next()?, MAX_REVISION)?))
        }
        Some(_) => return None,
    };
    if parts.next().is_some() {
        return None;
    }
    Some(Request { limit, base })
}

struct Retained {
    revision: u64,
    limit: usize,
    frame: ObservationFrame,
}

pub(super) struct RenderHistory {
    epoch: String,
    revision: u64,
    history: VecDeque<Retained>,
}

impl RenderHistory {
    pub(super) fn new() -> Self {
        // Unpredictability is not an authorization boundary; the epoch is
        // only a collision-resistant namespace for this observer listener.
        let epoch = format!(
            "{:016x}{:016x}",
            RandomState::new().hash_one("simumonde-stage-epoch-0"),
            RandomState::new().hash_one("simumonde-stage-epoch-1"),
        );
        Self {
            epoch,
            revision: 0,
            history: VecDeque::with_capacity(RETAINED),
        }
    }

    pub(super) fn observe(
        &mut self,
        request: Request<'_>,
        frame: ObservationFrame,
    ) -> Result<Vec<u8>, fmt::Error> {
        if self.revision == MAX_REVISION {
            *self = Self::new();
        }
        let revision = self.revision + 1;
        let mut full = format!(
            r#"{{"api":1,"epoch":"{}","revision":{revision},"tick":{},"time_seconds":{},"limit":{},"agents":["#,
            self.epoch, frame.tick, frame.time_seconds, request.limit,
        );
        render_rows(&mut full, &frame.agents)?;
        full.push_str("]}");
        let base = request.base.and_then(|(epoch, base)| {
            (epoch == self.epoch).then_some(base).and_then(|base| {
                self.history.iter().find(|saved| {
                    saved.revision == base
                        && saved.limit == request.limit
                        && saved.frame.tick <= frame.tick
                        && saved.frame.time_seconds <= frame.time_seconds
                })
            })
        });
        let response = if let Some(base) = base {
            let changes =
                SparseObservation::between(&base.frame, &frame).map_err(|_| fmt::Error)?;
            let mut delta = format!(
                r#"{{"api":1,"epoch":"{}","base_revision":{},"revision":{revision},"tick":{},"time_seconds":{},"limit":{},"remove":["#,
                self.epoch, base.revision, frame.tick, frame.time_seconds, request.limit,
            );
            for (index, id) in changes.removed().iter().enumerate() {
                if index > 0 {
                    delta.push(',');
                }
                write!(delta, "{id}")?;
            }
            delta.push_str(r#"],"upsert":["#);
            render_rows(&mut delta, changes.upserted())?;
            delta.push_str("]}");
            if delta.len() < full.len() {
                delta
            } else {
                full
            }
        } else {
            full
        };
        if self.history.len() == RETAINED {
            self.history.pop_front();
        }
        self.history.push_back(Retained {
            revision,
            limit: request.limit,
            frame,
        });
        self.revision = revision;
        Ok(response.into_bytes())
    }
}

fn render_rows(out: &mut String, rows: &[ObservedAgent]) -> fmt::Result {
    for (index, a) in rows.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write!(
            out,
            r#"{{"id":{},"x":{},"y":{},"moving":{},"at_goal":{}}}"#,
            a.id, a.x, a.y, a.moving, a.at_goal
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u32, x: f32) -> ObservedAgent {
        ObservedAgent {
            id,
            x,
            y: 1.0,
            moving: false,
            at_goal: true,
        }
    }

    #[test]
    fn stable_diff_recovers_additions_removals_and_changed_rows() {
        let mut history = RenderHistory::new();
        let first = ObservationFrame {
            tick: 1,
            time_seconds: 10.0,
            agents: (1..=12).map(|id| row(id, id as f32)).collect(),
        };
        let mut second = first.clone();
        second.agents.remove(1);
        second.agents[2].x = 4.5;
        second.agents.push(row(13, 13.0));
        let epoch = history.epoch.clone();
        history
            .observe(
                Request {
                    limit: 12,
                    base: None,
                },
                first,
            )
            .unwrap();
        let packet = history
            .observe(
                Request {
                    limit: 12,
                    base: Some((&epoch, 1)),
                },
                second,
            )
            .unwrap();
        let packet = std::str::from_utf8(&packet).unwrap();
        assert!(packet.contains(r#""base_revision":1,"revision":2,"tick":1"#));
        assert!(packet.contains(r#""remove":[2],"upsert":[{"id":4,"x":4.5"#));
        assert!(packet.contains(r#"{"id":13,"x":13"#));
        assert!(!packet.contains(r#"{"id":1,"x":"#));
    }
}
