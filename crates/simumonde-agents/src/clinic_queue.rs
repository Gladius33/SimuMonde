//! Legacy clinic service queue, independent of movement LOD and real medicine.
use std::collections::{BTreeMap, BTreeSet};

#[cfg(feature = "legacy-service-queue")]
pub mod standalone;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClinicCandidate {
    pub slot: usize,
    pub health: u8,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClinicReport {
    pub treated: Vec<usize>,
    pub wait_seconds: f64,
    pub abandoned: usize,
    pub abandoned_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClinicError;

const MAX_LEGACY_CLOCK: f64 = 9_007_199_254_740_991.0 / 4.0;
pub const MAX_SERVICE_SNAPSHOT_SLOTS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServiceWait {
    pub slot: usize,
    pub since: f64,
}

/// Clock and stable slot identity for the legacy game queue, not a World
/// checkpoint. Eligibility, scores and inventory remain caller-owned.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceWaitSnapshot {
    pub observed_at: f64,
    pub capacity: usize,
    pub waiting: Vec<ServiceWait>,
}

#[derive(Clone, Default)]
pub struct ClinicQueue {
    waiting: BTreeMap<usize, f64>,
}

fn slots(now: f64, previous: f64, rate: f64) -> usize {
    ((now * rate + 1e-7).floor() - (previous * rate + 1e-7).floor()).max(0.0) as usize
}

impl ClinicQueue {
    pub fn waiting(&self) -> &BTreeMap<usize, f64> {
        &self.waiting
    }

    /// Keep a canonical slot-keyed view without consuming an arrival or
    /// altering the timestamp used to order the next eligible candidates.
    pub fn snapshot(
        &self,
        observed_at: f64,
        capacity: usize,
    ) -> Result<ServiceWaitSnapshot, ClinicError> {
        if self.waiting.len() > MAX_SERVICE_SNAPSHOT_SLOTS {
            return Err(ClinicError);
        }
        let snapshot = ServiceWaitSnapshot {
            observed_at,
            capacity,
            waiting: self
                .waiting
                .iter()
                .map(|(&slot, &since)| ServiceWait { slot, since })
                .collect(),
        };
        validate_snapshot(&snapshot)?;
        Ok(snapshot)
    }

    /// Reject ambiguous or out-of-frontier rows before replacing live state.
    pub fn restore(&mut self, snapshot: &ServiceWaitSnapshot) -> Result<(), ClinicError> {
        validate_snapshot(snapshot)?;
        let entries = snapshot
            .waiting
            .iter()
            .map(|row| (row.slot, row.since))
            .collect::<Vec<_>>();
        self.restore_waiting(snapshot.capacity, snapshot.observed_at, &entries)
    }

    /// The caller supplies already arrived, eligible patients and owns stock
    /// and health changes. No person is served twice in one invocation.
    pub fn serve(
        &mut self,
        now: f64,
        previous: f64,
        tick: u64,
        capacity: usize,
        medicine: usize,
        candidates: &[ClinicCandidate],
    ) -> Result<ClinicReport, ClinicError> {
        if !now.is_finite()
            || !previous.is_finite()
            || previous < 0.0
            || now < previous
            || now > MAX_LEGACY_CLOCK
            || capacity == 0
            || self.waiting.iter().any(|(&i, &t)| i >= capacity || t > now)
        {
            return Err(ClinicError);
        }
        let mut seen = BTreeSet::new();
        if candidates
            .iter()
            .any(|c| c.slot >= capacity || c.health >= 75 || !seen.insert(c.slot))
        {
            return Err(ClinicError);
        }
        let mut result = ClinicReport::default();
        self.waiting.retain(|i, t| {
            if seen.contains(i) {
                true
            } else {
                result.abandoned += 1;
                result.abandoned_seconds += now - *t;
                false
            }
        });
        for c in candidates {
            self.waiting.entry(c.slot).or_insert(now);
        }
        let start = (tick % capacity as u64) as usize;
        let rank = |i: usize| {
            if i >= start {
                i - start
            } else {
                capacity - (start - i)
            }
        };
        let mut order = candidates.to_vec();
        order.sort_by(|a, b| {
            self.waiting[&a.slot]
                .total_cmp(&self.waiting[&b.slot])
                .then_with(|| rank(a.slot).cmp(&rank(b.slot)))
        });
        let mut budget = slots(now, previous, 10.0 / 3.0).min(medicine);
        let mut reserved = slots(now, previous, (10.0 / 3.0) / 4.0).min(budget);
        for pass in 0..3 {
            for c in &order {
                if budget == 0 || (pass == 0 && reserved == 0) {
                    break;
                }
                let Some(&since) = self.waiting.get(&c.slot) else {
                    continue;
                };
                let ordinary = c.health >= 30;
                if match pass {
                    0 => !ordinary || now - since < 60.0,
                    1 => ordinary,
                    _ => !ordinary,
                } {
                    continue;
                }
                self.waiting.remove(&c.slot);
                result.treated.push(c.slot);
                result.wait_seconds += now - since;
                budget -= 1;
                if pass == 0 {
                    reserved -= 1;
                }
            }
        }
        Ok(result)
    }
}

fn valid_observation_time(time: f64) -> bool {
    !time.is_sign_negative() && (0.0..=MAX_LEGACY_CLOCK).contains(&time)
}

fn validate_snapshot(snapshot: &ServiceWaitSnapshot) -> Result<(), ClinicError> {
    if !valid_observation_time(snapshot.observed_at)
        || !(1..=MAX_SERVICE_SNAPSHOT_SLOTS).contains(&snapshot.capacity)
        || snapshot.waiting.len() > snapshot.capacity
        || snapshot
            .waiting
            .windows(2)
            .any(|pair| pair[0].slot >= pair[1].slot)
        || snapshot.waiting.iter().any(|entry| {
            entry.slot >= snapshot.capacity
                || !valid_observation_time(entry.since)
                || entry.since > snapshot.observed_at
        })
    {
        return Err(ClinicError);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_queue_snapshot_preserves_wait_age_and_rejects_bad_rows_atomically() {
        let candidates = [0, 1, 3].map(|slot| ClinicCandidate { slot, health: 40 });
        let mut original = ClinicQueue::default();
        original.serve(10.0, 10.0, 0, 4, 0, &candidates).unwrap();
        let checkpoint = original.snapshot(15.0, 4).unwrap();
        let mut restored = ClinicQueue::default();
        restored.restore(&checkpoint).unwrap();
        for bad in [
            ServiceWaitSnapshot {
                observed_at: 9.0,
                ..checkpoint.clone()
            },
            ServiceWaitSnapshot {
                capacity: 0,
                ..checkpoint.clone()
            },
            ServiceWaitSnapshot {
                capacity: MAX_SERVICE_SNAPSHOT_SLOTS + 1,
                ..checkpoint.clone()
            },
            ServiceWaitSnapshot {
                waiting: vec![checkpoint.waiting[1], checkpoint.waiting[0]],
                ..checkpoint.clone()
            },
            ServiceWaitSnapshot {
                waiting: vec![checkpoint.waiting[0]; 2],
                ..checkpoint.clone()
            },
            ServiceWaitSnapshot {
                waiting: vec![ServiceWait {
                    slot: 1,
                    since: f64::NAN,
                }],
                ..checkpoint.clone()
            },
            ServiceWaitSnapshot {
                waiting: vec![ServiceWait {
                    slot: 1,
                    since: -0.0,
                }],
                ..checkpoint.clone()
            },
        ] {
            assert_eq!(restored.restore(&bad), Err(ClinicError));
            assert_eq!(restored.snapshot(15.0, 4).unwrap(), checkpoint);
        }
        let survivors = [candidates[1], candidates[2]];
        let expected = original.serve(16.0, 15.0, 1, 4, 1, &survivors).unwrap();
        assert_eq!(
            restored.serve(16.0, 15.0, 1, 4, 1, &survivors).unwrap(),
            expected
        );
        assert_eq!(expected.treated, [1]);
        assert_eq!(
            (
                expected.wait_seconds,
                expected.abandoned,
                expected.abandoned_seconds
            ),
            (6.0, 1, 6.0)
        );
    }

    #[test]
    fn reserved_capacity_and_rotation() {
        let mut q = ClinicQueue::default();
        let patients = (0..8)
            .map(|slot| ClinicCandidate {
                slot,
                health: if slot < 4 { 40 } else { 20 },
            })
            .collect::<Vec<_>>();
        assert!(
            q.serve(28_800.0, 28_800.0, 0, 8, 0, &patients)
                .unwrap()
                .treated
                .is_empty()
        );
        let r = q.serve(28_861.2, 28_860.0, 2, 8, 10, &patients).unwrap();
        assert_eq!(r.treated, [2, 4, 5, 6]);
        assert_eq!(q.waiting().len(), 4);
        let r = q.serve(28_862.4, 28_861.2, 3, 8, 0, &[]).unwrap();
        assert_eq!(r.abandoned, 4);
        assert!(q.waiting().is_empty());
    }

    #[test]
    fn invalid_inputs_do_not_mutate_waiting() {
        let mut q = ClinicQueue::default();
        let p = ClinicCandidate {
            slot: 0,
            health: 20,
        };
        q.serve(1.0, 1.0, 0, 1, 0, &[p]).unwrap();
        assert_eq!(q.serve(2.0, 1.0, 0, 1, 1, &[p, p]), Err(ClinicError));
        assert_eq!(q.waiting().get(&0), Some(&1.0));
    }
}

/// Restore the clinic queue without losing its original waiting timestamps.
impl ClinicQueue {
    pub fn restore_waiting(
        &mut self,
        population: usize,
        now: f64,
        entries: &[(usize, f64)],
    ) -> Result<(), ClinicError> {
        if population == 0 || !now.is_finite() || now < 0.0 || now > MAX_LEGACY_CLOCK {
            return Err(ClinicError);
        }
        let mut staged = BTreeMap::new();
        for &(slot, since) in entries {
            if slot >= population
                || !since.is_finite()
                || since < 0.0
                || since > now
                || staged.insert(slot, since).is_some()
            {
                return Err(ClinicError);
            }
        }
        self.waiting = staged;
        Ok(())
    }
}

#[cfg(test)]
mod checkpoint_tests {
    use super::*;

    #[test]
    fn restored_wait_retains_ordinary_reservation_and_atomicity() {
        let mut queue = ClinicQueue::default();
        queue
            .restore_waiting(2, 60.0, &[(0, 0.0), (1, 59.0)])
            .unwrap();
        let before = queue.waiting().clone();
        for entries in [
            vec![(0, 1.0), (0, 2.0)],
            vec![(2, 1.0)],
            vec![(1, f64::INFINITY)],
            vec![(1, 61.0)],
            vec![(1, -1.0)],
        ] {
            assert_eq!(queue.restore_waiting(2, 60.0, &entries), Err(ClinicError));
            assert_eq!(queue.waiting(), &before);
        }
        let candidates = [
            ClinicCandidate {
                slot: 0,
                health: 40,
            },
            ClinicCandidate {
                slot: 1,
                health: 20,
            },
        ];
        let report = queue.serve(61.2, 60.0, 1, 2, 1, &candidates).unwrap();
        assert_eq!(report.treated, [0]);
        assert_eq!(queue.waiting().get(&1), Some(&59.0));
    }
}
