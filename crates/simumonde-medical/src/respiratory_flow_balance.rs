//! Signed balance of two simultaneous fictional airflow values.
//!
//! Positive flow is inward, negative flow outward. Opposed flow is the
//! arithmetic overlap of inward and outward magnitudes, not a transfer
//! between regions or a statement about molecules. Supply observations
//! at the same instant, or both averages over the exact same interval;
//! do not mix these two kinds of values.

/// Decomposition into a signed net and nonnegative magnitudes, all in L/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RespiratoryFlowBalance {
    pub net_l_per_s: f64,
    pub inward_l_per_s: f64,
    pub outward_l_per_s: f64,
    pub opposed_l_per_s: f64,
}

/// Invalid observation or an unrepresentable aggregate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RespiratoryFlowBalanceError {
    NonFiniteFlow { index: usize },
    AggregateOverflow,
}

/// Split signed simultaneous observations without adding any model behavior.
pub fn flow_balance(
    flows_l_per_s: [f64; 2],
) -> Result<RespiratoryFlowBalance, RespiratoryFlowBalanceError> {
    let mut inward = 0.0;
    let mut outward = 0.0;
    for (index, flow) in flows_l_per_s.into_iter().enumerate() {
        if !flow.is_finite() {
            return Err(RespiratoryFlowBalanceError::NonFiniteFlow { index });
        }
        if flow > 0.0 {
            inward += flow;
        } else if flow < 0.0 {
            outward -= flow;
        }
    }
    let net = inward - outward;
    if !inward.is_finite() || !outward.is_finite() || !net.is_finite() {
        return Err(RespiratoryFlowBalanceError::AggregateOverflow);
    }
    Ok(RespiratoryFlowBalance {
        net_l_per_s: if net == 0.0 { 0.0 } else { net },
        inward_l_per_s: inward,
        outward_l_per_s: outward,
        opposed_l_per_s: inward.min(outward),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_cases_decompose_and_reverse_without_losing_magnitude() {
        for (flows, expected) in [
            ([1.5, 2.0], [3.5, 3.5, 0.0, 0.0]),
            ([-1.5, -2.0], [-3.5, 0.0, 3.5, 0.0]),
            ([3.0, -2.0], [1.0, 3.0, 2.0, 2.0]),
            ([-3.0, 2.0], [-1.0, 2.0, 3.0, 2.0]),
            ([2.0, -2.0], [0.0, 2.0, 2.0, 2.0]),
            ([f64::MAX, -f64::MAX], [0.0, f64::MAX, f64::MAX, f64::MAX]),
        ] {
            let actual = flow_balance(flows).unwrap();
            let RespiratoryFlowBalance {
                net_l_per_s: net,
                inward_l_per_s: inward,
                outward_l_per_s: outward,
                opposed_l_per_s: opposed,
            } = actual;
            assert_eq!([net, inward, outward, opposed], expected);
            assert_eq!(net, inward - outward);
            assert_eq!(opposed, inward.min(outward));
            assert_eq!(actual, flow_balance([flows[1], flows[0]]).unwrap());
            let reversed = flow_balance(flows.map(|value| -value)).unwrap();
            assert_eq!(reversed.net_l_per_s, -net);
            assert_eq!(reversed.inward_l_per_s, outward);
            assert_eq!(reversed.outward_l_per_s, inward);
            assert_eq!(reversed.opposed_l_per_s, opposed);
        }
    }

    #[test]
    fn all_zero_outputs_have_positive_zero_encoding() {
        for zero_flows in [[-0.0, -0.0], [0.0, -0.0], [0.0, 0.0]] {
            let actual = flow_balance(zero_flows).unwrap();
            assert_eq!(actual.net_l_per_s.to_bits(), 0);
            assert_eq!(actual.inward_l_per_s.to_bits(), 0);
            assert_eq!(actual.outward_l_per_s.to_bits(), 0);
            assert_eq!(actual.opposed_l_per_s.to_bits(), 0);
        }
        assert_eq!(flow_balance([1.0, -1.0]).unwrap().net_l_per_s.to_bits(), 0);
    }

    #[test]
    fn rejects_nonfinite_values_and_same_direction_aggregate_overflow() {
        for (flows, index) in [
            ([f64::NAN, 1.0], 0),
            ([1.0, f64::INFINITY], 1),
            ([f64::NEG_INFINITY, 1.0], 0),
        ] {
            assert_eq!(
                flow_balance(flows),
                Err(RespiratoryFlowBalanceError::NonFiniteFlow { index })
            );
        }
        for flows in [[f64::MAX, f64::MAX], [-f64::MAX, -f64::MAX]] {
            assert_eq!(
                flow_balance(flows),
                Err(RespiratoryFlowBalanceError::AggregateOverflow)
            );
        }
    }
}
