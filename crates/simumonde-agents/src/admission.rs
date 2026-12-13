//! Sparse FIFO admission requests from the legacy occupancy component.
//! Building geometry, capacity decisions and the reverse index are separate.

use std::collections::BTreeMap;

pub mod venue;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Request {
    pub id: u32,
    pub first: f64,
    pub last: f64,
}

#[derive(Debug, Clone, Copy)]
struct Node {
    request: Request,
    prev: Option<u32>,
    next: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueError {
    InvalidTime,
    InvalidSnapshot,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WaitingStats {
    pub waiting: usize,
    pub oldest_seconds: f64,
    pub mean_seconds: f64,
    pub overdue: usize,
}

/// Linked order with indexed deletion, allocating only for active requests.
/// BTreeMap operations are logarithmic; no tombstone or per-agent scan.
#[derive(Debug, Default)]
pub struct AdmissionQueue {
    nodes: BTreeMap<u32, Node>,
    head: Option<u32>,
    tail: Option<u32>,
}

fn valid_time(value: f64) -> bool {
    value.is_finite() && value >= 0.0
}

impl AdmissionQueue {
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn first_id(&self) -> Option<u32> {
        self.head
    }

    pub fn contains(&self, id: u32) -> bool {
        self.nodes.contains_key(&id)
    }

    pub(crate) fn exact_request(&self, id: u32) -> Option<Request> {
        self.nodes.get(&id).map(|node| node.request)
    }

    pub fn requests(&self) -> impl Iterator<Item = Request> + '_ {
        let mut next = self.head;
        std::iter::from_fn(move || {
            let node = self.nodes.get(&next?)?;
            next = node.next;
            Some(node.request)
        })
    }

    fn append(&mut self, request: Request) {
        let id = request.id;
        let node = Node {
            request,
            prev: self.tail,
            next: None,
        };
        if let Some(tail) = self.tail {
            self.nodes.get_mut(&tail).expect("tail exists").next = Some(id);
        } else {
            self.head = Some(id);
        }
        self.tail = Some(id);
        self.nodes.insert(id, node);
    }

    /// Renew without moving the request to the back or rewinding last contact.
    pub fn request(&mut self, id: u32, now: f64) -> Result<(), QueueError> {
        if !valid_time(now) {
            return Err(QueueError::InvalidTime);
        }
        if let Some(node) = self.nodes.get_mut(&id) {
            node.request.last = node.request.last.max(now);
        } else {
            self.append(Request {
                id,
                first: now,
                last: now,
            });
        }
        Ok(())
    }

    pub fn cancel(&mut self, id: u32) -> bool {
        let Some(node) = self.nodes.remove(&id) else {
            return false;
        };
        if let Some(prev) = node.prev {
            self.nodes.get_mut(&prev).expect("previous exists").next = node.next;
        } else {
            self.head = node.next;
        }
        if let Some(next) = node.next {
            self.nodes.get_mut(&next).expect("next exists").prev = node.prev;
        } else {
            self.tail = node.prev;
        }
        true
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.head = None;
        self.tail = None;
    }

    /// Expire strictly after the TTL since the last contact, not first arrival.
    pub fn prune(&mut self, now: f64, ttl: f64) -> Result<usize, QueueError> {
        if !valid_time(now) || !valid_time(ttl) {
            return Err(QueueError::InvalidTime);
        }
        let mut removed = 0;
        let mut next = self.head;
        while let Some(id) = next {
            let node = self.nodes[&id];
            next = node.next;
            if now - node.request.last > ttl {
                self.cancel(id);
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Replace the queue only after validating the complete snapshot.
    /// IDs are historical zero-based population slots.
    pub fn restore(
        &mut self,
        requests: &[Request],
        population: u32,
        now: f64,
    ) -> Result<(), QueueError> {
        if !valid_time(now) {
            return Err(QueueError::InvalidTime);
        }
        if requests.len() > population as usize {
            return Err(QueueError::InvalidSnapshot);
        }
        let mut candidate = Self::default();
        for &r in requests {
            if r.id >= population
                || !valid_time(r.first)
                || !valid_time(r.last)
                || r.first > r.last
                || r.last > now
                || candidate.contains(r.id)
            {
                return Err(QueueError::InvalidSnapshot);
            }
            candidate.append(r);
        }
        *self = candidate;
        Ok(())
    }

    /// Look up the age from first arrival, independent of later renewal.
    pub fn waiting_age(&self, id: u32, now: f64) -> Result<Option<f64>, QueueError> {
        if !valid_time(now) {
            return Err(QueueError::InvalidTime);
        }
        Ok(self
            .nodes
            .get(&id)
            .map(|node| (now - node.request.first).max(0.0)))
    }

    pub fn report(&self, now: f64, threshold: f64) -> Result<WaitingStats, QueueError> {
        if !valid_time(now) || !valid_time(threshold) {
            return Err(QueueError::InvalidTime);
        }
        let mut stats = WaitingStats {
            waiting: self.len(),
            ..WaitingStats::default()
        };
        let mut total = 0.0;
        for r in self.requests() {
            let age = (now - r.first).max(0.0);
            stats.oldest_seconds = stats.oldest_seconds.max(age);
            total += age;
            if age >= threshold {
                stats.overdue += 1;
            }
        }
        if stats.waiting != 0 {
            let count = stats.waiting as f64;
            stats.mean_seconds = if total.is_finite() {
                total / count
            } else {
                // All ages are nonnegative and finite. Normalize by their maximum
                // only on overflow, preserving ordinary sums and reference rounding.
                let scaled: f64 = self
                    .requests()
                    .map(|r| (now - r.first).max(0.0) / stats.oldest_seconds)
                    .sum();
                stats.oldest_seconds * (scaled / count).min(1.0)
            };
        }
        Ok(stats)
    }
}
