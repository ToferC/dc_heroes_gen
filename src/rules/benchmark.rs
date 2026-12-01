//! Benchmark APs: what an AP value means in the real world.
//!
//! Each AP doubles the previous value. Beyond the table (20 APs), values keep doubling
//! from the 20 AP row. AP equations: Distance = Speed + Time; a phase is 4 seconds (0 APs
//! of time) and an hour is 10 APs of time.

use serde::Serialize;

use super::catalog::{Attribute, PowerDef, Range, WEALTH_INCOME};

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Benchmark {
    pub aps: u32,
    pub time: &'static str,
    pub distance: &'static str,
    pub weight: &'static str,
    pub volume: &'static str,
    pub money: &'static str,
    pub information: &'static str,
}

const fn b(
    aps: u32, time: &'static str, distance: &'static str, weight: &'static str,
    volume: &'static str, money: &'static str, information: &'static str,
) -> Benchmark {
    Benchmark { aps, time, distance, weight, volume, money, information }
}

pub const BENCHMARKS: [Benchmark; 21] = [
    b(0, "4 seconds", "10 ft", "sack of grain (50 lbs)", "1 cu ft", "$25", "paragraph"),
    b(1, "8 seconds", "20 ft", "human child (100 lbs)", "2 cu ft", "$50", "typed page"),
    b(2, "16 seconds", "40 ft", "human adult (180 lbs)", "4 cu ft", "$100", "2 typed pages"),
    b(3, "32 seconds", "80 ft", "lion (400 lbs)", "8 cu ft", "$200", "1,000 words"),
    b(4, "1 minute", "150 ft", "10' high tree (700 lbs)", "15 cu ft", "$400", "chapter from a book"),
    b(5, "2 minutes", "100 yds", "grizzly bear (1/2 ton)", "30 cu ft", "$800", "term paper"),
    b(6, "4 minutes", "200 yds", "car (1.5 tons)", "60 cu ft", "$1,500", "short story"),
    b(7, "8 minutes", "1/8 mile", "elephant (3 tons)", "125 cu ft", "$3,000", "64K memory"),
    b(8, "16 minutes", "1/4 mile", "semi truck (6.5 tons)", "250 cu ft", "$6,000", "novella"),
    b(9, "32 minutes", "1/2 mile", "light tank (12.5 tons)", "500 cu ft", "$12,500", "paperback novel"),
    b(10, "1 hour", "1 mile", "DC-9 airplane (25 tons)", "1,000 cu ft", "$25,000", "elementary textbook"),
    b(11, "2 hours", "2 miles", "battle tank (40 tons)", "2,000 cu ft", "$50,000", "1 megabyte memory"),
    b(12, "4 hours", "4 miles", "blue whale (60 tons)", "4,000 cu ft", "$100,000", "Tolstoy's \"War and Peace\""),
    b(13, "8 hours", "8 miles", "Boeing 747 (110 tons)", "8,000 cu ft", "$200,000", ""),
    b(14, "16 hours", "16 miles", "C-5A Galaxy (240 tons)", "15,000 cu ft", "$400,000", ""),
    b(15, "1 day", "30 miles", "freighter (450 tons)", "32,000 cu ft", "$800,000", "1 year of DC Comics"),
    b(16, "2 days", "60 miles", "destroyer (900 tons)", "65,000 cu ft", "$1,500,000", "set of encyclopedias"),
    b(17, "5 days", "125 miles", "small building (1,800 tons)", "130,000 cu ft", "$3,000,000", "Oxford English Dictionary"),
    b(18, "1 week", "250 miles", "loaded train (3,800 tons)", "260,000 cu ft", "$6,000,000", ""),
    b(19, "2 weeks", "500 miles", "battleship (12,500 tons)", "500,000 cu ft", "$12,000,000", ""),
    b(20, "1 month", "1,000 miles", "submarine (25,000 tons)", "1,000,000 cu ft", "$25,000,000", ""),
];

/// APs of time in one hour.
const HOUR_APS: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    Time,
    Distance,
    Weight,
    Volume,
    Money,
}

/// "12,345" or, for very large values, "1.2e15".
fn number(value: f64) -> String {
    if value >= 1e12 {
        return format!("{value:.1e}");
    }
    let whole = value.round() as u64;
    let digits = whole.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Real-world value of `aps` APs of a measure.
pub fn value(measure: Measure, aps: u32) -> String {
    if let Some(row) = BENCHMARKS.get(aps as usize) {
        return match measure {
            Measure::Time => row.time,
            Measure::Distance => row.distance,
            Measure::Weight => row.weight,
            Measure::Volume => row.volume,
            Measure::Money => row.money,
        }
        .to_owned();
    }
    let doublings = 2f64.powi((aps - 20) as i32);
    match measure {
        Measure::Time => {
            let months = doublings;
            match months / 12.0 {
                years if years >= 10.0 => format!("{} years", number(years)),
                years if years >= 1.0 => format!("{years:.1} years"),
                _ => format!("{} months", number(months)),
            }
        }
        Measure::Distance => format!("{} miles", number(1_000.0 * doublings)),
        Measure::Weight => format!("{} tons", number(25_000.0 * doublings)),
        Measure::Volume => format!("{} cu ft", number(1_000_000.0 * doublings)),
        Measure::Money => format!("${}", number(25_000_000.0 * doublings)),
    }
}

/// What a Power's APs measure, beyond its range.
enum Effect {
    /// APs of distance per phase.
    Movement,
    /// APs of distance per leap.
    Leap,
    /// APs of weight moved.
    Lift,
}

fn effect(power: &str) -> Option<Effect> {
    match power {
        "Flight" | "Running" | "Swimming" | "Gliding" => Some(Effect::Movement),
        "Jumping" => Some(Effect::Leap),
        "Telekinesis" => Some(Effect::Lift),
        _ => None,
    }
}

fn range_aps(range: Range, aps: u32) -> Option<u32> {
    match range {
        Range::Normal => Some(aps),
        Range::Plus(n) => Some(aps + n as u32),
        Range::Aps(n) => Some(n as u32),
        _ => None,
    }
}

/// Plain-language meaning of a Power at `aps` APs.
pub fn describe_power(def: &PowerDef, aps: u32) -> Vec<String> {
    let distance = |aps| value(Measure::Distance, aps);
    let mut lines = vec![];
    match effect(def.name) {
        Some(Effect::Movement) => lines.push(format!(
            "Moves {aps} APs ({}) per phase; {} APs ({}) in 1 hour",
            distance(aps), aps + HOUR_APS, distance(aps + HOUR_APS),
        )),
        Some(Effect::Leap) => lines.push(format!("Leaps {aps} APs ({})", distance(aps))),
        Some(Effect::Lift) => lines.push(format!("Moves {aps} APs of weight ({})", value(Measure::Weight, aps))),
        None => {}
    }
    if let Some(range) = range_aps(def.range, aps) {
        lines.push(format!("Range {range} APs ({})", distance(range)));
    }
    lines
}

/// Plain-language meaning of an Attribute at `aps` APs.
pub fn describe_attribute(attribute: Attribute, aps: u32) -> Option<String> {
    match attribute {
        Attribute::Str => Some(format!("Lifts {}", value(Measure::Weight, aps))),
        _ => None,
    }
}

/// Approximate annual income for `aps` APs of Wealth.
pub fn describe_wealth(aps: u32) -> String {
    match WEALTH_INCOME.get(aps as usize) {
        Some(income) => format!("About ${} a year", number(*income as f64)),
        None => format!("Over ${} a year", number(*WEALTH_INCOME.last().unwrap() as f64)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::catalog::power;

    #[test]
    fn uses_benchmarks_then_doubles() {
        assert_eq!(value(Measure::Distance, 10), "1 mile");
        assert_eq!(value(Measure::Distance, 20), "1,000 miles");
        assert_eq!(value(Measure::Distance, 21), "2,000 miles");
        assert_eq!(value(Measure::Time, 22), "4 months");
        assert_eq!(value(Measure::Time, 24), "1.3 years");
        assert_eq!(value(Measure::Weight, 22), "100,000 tons");
        assert_eq!(value(Measure::Money, 60), "$2.7e19");
    }

    #[test]
    fn describes_range_and_movement() {
        assert_eq!(describe_power(power("Energy Blast").unwrap(), 10), ["Range 10 APs (1 mile)"]);
        assert_eq!(
            describe_power(power("Flight").unwrap(), 10),
            ["Moves 10 APs (1 mile) per phase; 20 APs (1,000 miles) in 1 hour"]
        );
        assert_eq!(describe_power(power("Teleportation").unwrap(), 3), ["Range 10 APs (1 mile)"]);
        assert!(describe_power(power("Invulnerability").unwrap(), 10).is_empty());
    }

    #[test]
    fn describes_strength_and_wealth() {
        assert_eq!(describe_attribute(Attribute::Str, 6).as_deref(), Some("Lifts car (1.5 tons)"));
        assert_eq!(describe_attribute(Attribute::Dex, 6), None);
        assert_eq!(describe_wealth(5), "About $40,000 a year");
    }
}
