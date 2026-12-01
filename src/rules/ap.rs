//! AP Purchase Chart: the Hero Point cost of buying APs at a given Factor Cost.
//!
//! The printed chart follows a simple rule:
//! - 1 AP costs half the Factor Cost, rounded up;
//! - 2–40 APs cost Factor Cost × a per-AP multiplier (the chart's Factor Cost 1 column);
//! - each AP over 40 adds 50 × Factor Cost;
//! - nothing costs less than 1 HP per AP (only affects Factor Cost 1 at 2–5 APs);
//! - Factor Costs over 10 cost the sum of Factor Cost 10 and the remainder
//!   (Factor Cost 15 = Factor Cost 10 + Factor Cost 5).
//!
//! Known misprints in the printed chart, corrected here:
//! 4 and 5 APs at Factor Cost 10 (printed 3, 4; should be 30, 40),
//! 15 APs at Factor Cost 2 (printed 60; should be 80),
//! 38 APs at Factor Costs 2 and 3 (printed 1500, 1000; should be 1000, 1500).

/// Hero Point multiplier per AP value (index = APs) for 2–40 APs.
const MULTIPLIER: [u32; 41] = [
    0, 0, 1, 2, 3, 4, 6, 8, 10, 12, // 0–9
    16, 20, 24, 28, 32, 40, 45, 50, 55, 60, // 10–19
    65, 70, 80, 90, 100, 110, 120, 130, 150, 175, // 20–29
    200, 225, 250, 275, 300, 350, 400, 450, 500, 550, // 30–39
    600, // 40
];

/// Hero Point cost of `aps` APs at `factor_cost` (at least 1).
pub fn ap_cost(factor_cost: u32, aps: u32) -> u32 {
    let tens = u64::from(factor_cost / 10).saturating_mul(chart_cost(10, aps));
    let rest = match factor_cost % 10 {
        0 => 0,
        fc => chart_cost(fc, aps),
    };
    u32::try_from(tens.saturating_add(rest)).unwrap_or(u32::MAX)
}

/// Hero Point cost from the printed chart (Factor Cost 1–10), without overflow.
fn chart_cost(factor_cost: u32, aps: u32) -> u64 {
    let (fc, aps) = (u64::from(factor_cost), u64::from(aps));
    let cost = match aps {
        0 => 0,
        1 => fc.div_ceil(2),
        2..=40 => fc * u64::from(MULTIPLIER[aps as usize]),
        _ => fc * (u64::from(MULTIPLIER[40]) + 50 * (aps - 40)),
    };
    cost.max(aps)
}

#[cfg(test)]
mod tests {
    use super::ap_cost;

    fn row(aps: u32) -> Vec<u32> {
        (1..=10).map(|fc| ap_cost(fc, aps)).collect()
    }

    #[test]
    fn matches_irregular_rows() {
        assert_eq!(row(1), [1, 1, 2, 2, 3, 3, 4, 4, 5, 5]);
        assert_eq!(row(2), [2, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        assert_eq!(row(3), [3, 4, 6, 8, 10, 12, 14, 16, 18, 20]);
        assert_eq!(row(4), [4, 6, 9, 12, 15, 18, 21, 24, 27, 30]);
        assert_eq!(row(5), [5, 8, 12, 16, 20, 24, 28, 32, 36, 40]);
    }

    #[test]
    fn matches_regular_rows() {
        assert_eq!(row(6), [6, 12, 18, 24, 30, 36, 42, 48, 54, 60]);
        assert_eq!(row(15), [40, 80, 120, 160, 200, 240, 280, 320, 360, 400]);
        assert_eq!(row(29), [175, 350, 525, 700, 875, 1050, 1225, 1400, 1575, 1750]);
        assert_eq!(row(38), [500, 1000, 1500, 2000, 2500, 3000, 3500, 4000, 4500, 5000]);
        assert_eq!(row(40), [600, 1200, 1800, 2400, 3000, 3600, 4200, 4800, 5400, 6000]);
    }

    #[test]
    fn adds_fifty_per_factor_cost_over_40() {
        assert_eq!(ap_cost(1, 41), 650);
        assert_eq!(ap_cost(10, 42), 7000);
    }

    #[test]
    fn splits_factor_costs_over_10() {
        assert_eq!(ap_cost(15, 8), ap_cost(10, 8) + ap_cost(5, 8));
        assert_eq!(ap_cost(23, 4), ap_cost(10, 4) * 2 + ap_cost(3, 4));
    }

    #[test]
    fn extreme_inputs_saturate_instead_of_overflowing() {
        assert_eq!(ap_cost(u32::MAX, u32::MAX), u32::MAX);
        assert_eq!(ap_cost(2_000_000_000, 3), 4_000_000_000); // 200,000,000 × FC 10 (20 HP)
    }

    #[test]
    fn zero_aps_cost_nothing() {
        assert_eq!(ap_cost(7, 0), 0);
    }
}
