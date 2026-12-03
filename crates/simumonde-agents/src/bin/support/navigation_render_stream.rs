//! Ephemeral, per-listener stream over the published visible observation only.
use simumonde_agents::mobility_observation::VISIBLE_FRAME_LIMIT;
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
            let (removed, upserted) = changes(&base.frame.agents, &frame.agents);
            let mut delta = format!(
                r#"{{"api":1,"epoch":"{}","base_revision":{},"revision":{revision},"tick":{},"time_seconds":{},"limit":{},"remove":["#,
                self.epoch, base.revision, frame.tick, frame.time_seconds, request.limit,
            );
            for (index, id) in removed.iter().enumerate() {
                if index > 0 {
                    delta.push(',');
                }
                write!(delta, "{id}")?;
            }
            delta.push_str(r#"],"upsert":["#);
            render_rows(&mut delta, &upserted)?;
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

fn changes(
    previous: &[ObservedAgent],
    current: &[ObservedAgent],
) -> (Vec<u32>, Vec<ObservedAgent>) {
    let mut removed = Vec::new();
    let mut upserted = Vec::new();
    let mut before = previous.iter().peekable();
    for agent in current {
        while before.peek().is_some_and(|old| old.id < agent.id) {
            if let Some(old) = before.next() {
                removed.push(old.id);
            }
        }
        if before.peek().is_some_and(|old| old.id == agent.id) {
            if before.next() != Some(agent) {
                upserted.push(*agent);
            }
        } else {
            upserted.push(*agent);
        }
    }
    removed.extend(before.map(|agent| agent.id));
    (removed, upserted)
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
        let first = [row(1, 1.0), row(2, 2.0), row(4, 4.0), row(8, 8.0)];
        let second = [row(1, 1.0), row(3, 3.0), row(4, 4.5), row(6, 6.0)];
        let (remove, update) = changes(&first, &second);
        assert_eq!(remove, [2, 8]);
        assert_eq!(update, [row(3, 3.0), row(4, 4.5), row(6, 6.0)]);
        let mut recovered: std::collections::BTreeMap<_, _> =
            first.into_iter().map(|a| (a.id, a)).collect();
        for id in remove {
            recovered.remove(&id);
        }
        for a in update {
            recovered.insert(a.id, a);
        }
        assert_eq!(recovered.into_values().collect::<Vec<_>>(), second);
    }
}
