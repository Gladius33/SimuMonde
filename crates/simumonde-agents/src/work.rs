//! Conservative historical work-time accounting, without cash mutation.

#[derive(Debug, Clone, Copy)]
pub struct WorkFrame {
    pub at_destination: bool,
    pub working: bool,
    pub employed: bool,
    pub workplace_open: bool,
    pub previous_working: bool,
    pub unchanged_goal: bool,
    pub inside_workplace: bool,
    pub goal_inside_workplace: bool,
    pub previous_arrived: bool,
    pub previous_inside_workplace: bool,
    pub elapsed: f64,
    pub direct_arrival_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkCredit {
    pub remaining: f32,
    pub periods: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkError;

/// Compute completed 1200-second periods; the economy owner pays wages and
/// produces goods. Preserve the reference Float32Array rounding before division.
pub fn accrue_work(previous: f32, f: WorkFrame) -> Result<WorkCredit, WorkError> {
    if !previous.is_finite()
        || !(0.0..1200.0).contains(&previous)
        || !f.elapsed.is_finite()
        || !(0.0..=86_400.0).contains(&f.elapsed)
        || !f.direct_arrival_seconds.is_finite()
        || !(0.0..=f.elapsed).contains(&f.direct_arrival_seconds)
    {
        return Err(WorkError);
    }
    let mut remaining = previous;
    if !(f.at_destination && f.working && f.employed && f.workplace_open) {
        return Ok(WorkCredit {
            remaining,
            periods: 0,
        });
    }
    if f.previous_working && f.unchanged_goal && f.inside_workplace && f.goal_inside_workplace {
        let credit = if f.direct_arrival_seconds > 0.0 {
            f.direct_arrival_seconds
        } else if f.previous_arrived && f.previous_inside_workplace {
            f.elapsed
        } else {
            0.0
        };
        remaining = (f64::from(remaining) + credit) as f32;
    }
    let periods = (f64::from(remaining) / 1200.0).floor() as u32;
    if periods > 0 {
        remaining %= 1200.0;
    }
    Ok(WorkCredit { remaining, periods })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> WorkFrame {
        WorkFrame {
            at_destination: true,
            working: true,
            employed: true,
            workplace_open: true,
            previous_working: true,
            unchanged_goal: true,
            inside_workplace: true,
            goal_inside_workplace: true,
            previous_arrived: true,
            previous_inside_workplace: true,
            elapsed: 2400.0,
            direct_arrival_seconds: 0.0,
        }
    }

    #[test]
    fn historical_work_periods_and_direct_arrival() {
        let f = frame();
        assert_eq!(
            accrue_work(1100.0, f),
            Ok(WorkCredit {
                remaining: 1100.0,
                periods: 2
            })
        );
        let f = WorkFrame {
            previous_arrived: false,
            direct_arrival_seconds: 2350.0,
            ..f
        };
        assert_eq!(
            accrue_work(1100.0, f),
            Ok(WorkCredit {
                remaining: 1050.0,
                periods: 2
            })
        );
        let f = WorkFrame {
            previous_working: false,
            ..f
        };
        assert_eq!(
            accrue_work(1100.0, f),
            Ok(WorkCredit {
                remaining: 1100.0,
                periods: 0
            })
        );
    }

    #[test]
    fn exact_historical_work_credit_trace() {
        let mut cases = 0;
        for row in include_str!("../../../fixtures/work-credit-v0.4.126.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = row.split('\t').collect();
            let v: Vec<f64> = fields[1..].iter().map(|s| s.parse().unwrap()).collect();
            assert_eq!(v.len(), 10);
            let f = WorkFrame {
                elapsed: v[1],
                direct_arrival_seconds: v[2],
                at_destination: v[3] != 0.0,
                inside_workplace: v[4] != 0.0,
                goal_inside_workplace: v[5] != 0.0,
                previous_arrived: v[6] != 0.0,
                previous_inside_workplace: v[7] != 0.0,
                ..frame()
            };
            let credit = accrue_work(v[0] as f32, f).unwrap();
            assert_eq!(credit.remaining.to_bits(), v[8] as u32, "{}", fields[0]);
            assert_eq!(credit.periods, v[9] as u32, "{}", fields[0]);
            cases += 1;
        }
        assert_eq!(cases, 7);
    }

    #[test]
    fn closure_and_invalid_elapsed_do_not_accrue() {
        let f = WorkFrame {
            workplace_open: false,
            ..frame()
        };
        assert_eq!(
            accrue_work(1199.0, f),
            Ok(WorkCredit {
                remaining: 1199.0,
                periods: 0
            })
        );
        let f = WorkFrame {
            direct_arrival_seconds: 2401.0,
            ..frame()
        };
        assert_eq!(accrue_work(1199.0, f), Err(WorkError));
    }
}
