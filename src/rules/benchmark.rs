//! Benchmark APs: what an AP value means in the real world.
//!
//! Each AP doubles the previous value. Beyond the table (20 APs), values keep doubling
//! from the 20 AP row. AP equations: Distance = Speed + Time; a phase is 4 seconds (0 APs
//! of time) and an hour is 10 APs of time.
//!
//! Imperial values use the book's wording; metric values are rounded to sensible
//! numbers following the same progression rather than converted exactly.

use serde::{Deserialize, Serialize};

use super::catalog::{Attribute, PowerDef, Range, WEALTH_INCOME};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    #[default]
    Metric,
    Imperial,
}

impl Units {
    /// Parses a stored preference, defaulting to metric.
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("imperial") => Units::Imperial,
            _ => Units::Metric,
        }
    }
}

/// An imperial and a metric reading of the same benchmark.
type Pair = (&'static str, &'static str);

/// One row of the Benchmark APs table.
#[derive(Debug, Clone, Copy)]
struct Row {
    time: &'static str,
    distance: Pair,
    thing: &'static str,
    weight: Pair,
    volume: Pair,
    money: &'static str,
    information: &'static str,
}

const fn r(
    time: &'static str, distance: Pair, thing: &'static str, weight: Pair, volume: Pair,
    money: &'static str, information: &'static str,
) -> Row {
    Row { time, distance, thing, weight, volume, money, information }
}

/// Indexed by APs.
const ROWS: [Row; 21] = [
    r("4 seconds", ("10 ft", "3 m"), "sack of grain", ("50 lbs", "25 kg"), ("1 cu ft", "30 L"), "$25", "paragraph"),
    r("8 seconds", ("20 ft", "6 m"), "human child", ("100 lbs", "50 kg"), ("2 cu ft", "60 L"), "$50", "typed page"),
    r("16 seconds", ("40 ft", "12 m"), "human adult", ("180 lbs", "80 kg"), ("4 cu ft", "120 L"), "$100", "2 typed pages"),
    r("32 seconds", ("80 ft", "25 m"), "lion", ("400 lbs", "200 kg"), ("8 cu ft", "250 L"), "$200", "1,000 words"),
    r("1 minute", ("150 ft", "50 m"), "10' high tree", ("700 lbs", "300 kg"), ("15 cu ft", "400 L"), "$400", "chapter from a book"),
    r("2 minutes", ("100 yds", "100 m"), "grizzly bear", ("1/2 ton", "500 kg"), ("30 cu ft", "1 m³"), "$800", "term paper"),
    r("4 minutes", ("200 yds", "200 m"), "car", ("1.5 tons", "1.5 t"), ("60 cu ft", "2 m³"), "$1,500", "short story"),
    r("8 minutes", ("1/8 mile", "250 m"), "elephant", ("3 tons", "3 t"), ("125 cu ft", "3.5 m³"), "$3,000", "64K memory"),
    r("16 minutes", ("1/4 mile", "400 m"), "semi truck", ("6.5 tons", "6 t"), ("250 cu ft", "7 m³"), "$6,000", "novella"),
    r("32 minutes", ("1/2 mile", "800 m"), "light tank", ("12.5 tons", "12 t"), ("500 cu ft", "15 m³"), "$12,500", "paperback novel"),
    r("1 hour", ("1 mile", "1.5 km"), "DC-9 airplane", ("25 tons", "25 t"), ("1,000 cu ft", "30 m³"), "$25,000", "elementary textbook"),
    r("2 hours", ("2 miles", "3 km"), "battle tank", ("40 tons", "40 t"), ("2,000 cu ft", "60 m³"), "$50,000", "1 megabyte memory"),
    r("4 hours", ("4 miles", "6 km"), "blue whale", ("60 tons", "50 t"), ("4,000 cu ft", "120 m³"), "$100,000", "Tolstoy's \"War and Peace\""),
    r("8 hours", ("8 miles", "12 km"), "Boeing 747", ("110 tons", "100 t"), ("8,000 cu ft", "250 m³"), "$200,000", ""),
    r("16 hours", ("16 miles", "25 km"), "C-5A Galaxy", ("240 tons", "200 t"), ("15,000 cu ft", "400 m³"), "$400,000", ""),
    r("1 day", ("30 miles", "50 km"), "freighter", ("450 tons", "400 t"), ("32,000 cu ft", "900 m³"), "$800,000", "1 year of DC Comics"),
    r("2 days", ("60 miles", "100 km"), "destroyer", ("900 tons", "800 t"), ("65,000 cu ft", "1,800 m³"), "$1,500,000", "set of encyclopedias"),
    r("5 days", ("125 miles", "200 km"), "small building", ("1,800 tons", "1,600 t"), ("130,000 cu ft", "3,500 m³"), "$3,000,000", "Oxford English Dictionary"),
    r("1 week", ("250 miles", "400 km"), "loaded train", ("3,800 tons", "3,500 t"), ("260,000 cu ft", "7,000 m³"), "$6,000,000", ""),
    r("2 weeks", ("500 miles", "800 km"), "battleship", ("12,500 tons", "12,000 t"), ("500,000 cu ft", "15,000 m³"), "$12,000,000", ""),
    r("1 month", ("1,000 miles", "1,500 km"), "submarine", ("25,000 tons", "25,000 t"), ("1,000,000 cu ft", "30,000 m³"), "$25,000,000", ""),
];

/// Beyond the table, values double from these 20 AP amounts: (amount, imperial unit, metric unit).
const BEYOND: [(Measure, (f64, &str), (f64, &str)); 3] = [
    (Measure::Distance, (1_000.0, "miles"), (1_500.0, "km")),
    (Measure::Weight, (25_000.0, "tons"), (25_000.0, "t")),
    (Measure::Volume, (1_000_000.0, "cu ft"), (30_000.0, "m³")),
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
    let digits = (value.round() as u64).to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// One decimal below 10, whole numbers above.
fn amount(value: f64) -> String {
    match value < 10.0 {
        true => format!("{value:.1}").trim_end_matches(".0").to_owned(),
        false => number(value),
    }
}

fn time_beyond(aps: u32) -> String {
    let months = 2f64.powi(aps as i32 - 20);
    match months / 12.0 {
        years if years >= 1.0 => format!("{} years", amount(years)),
        _ => format!("{} months", number(months)),
    }
}

/// Real-world value of `aps` APs of a measure.
pub fn value(measure: Measure, aps: u32, units: Units) -> String {
    let doublings = || 2f64.powi(aps as i32 - 20);
    let Some(row) = ROWS.get(aps as usize) else {
        return match measure {
            Measure::Time => time_beyond(aps),
            Measure::Money => format!("${}", number(25e6 * doublings())),
            _ => {
                let (_, imperial, metric) = BEYOND.iter().find(|(m, _, _)| *m == measure).unwrap();
                let (base, unit) = if units == Units::Metric { metric } else { imperial };
                format!("{} {unit}", number(base * doublings()))
            }
        };
    };
    let pick = |(imperial, metric): Pair| if units == Units::Metric { metric } else { imperial };
    match measure {
        Measure::Time => row.time,
        Measure::Money => row.money,
        Measure::Distance => pick(row.distance),
        Measure::Weight => pick(row.weight),
        Measure::Volume => pick(row.volume),
    }
    .to_owned()
}

/// Weight with the table's example object, e.g. "car (1.4 t)".
fn weight(aps: u32, units: Units) -> String {
    let value = value(Measure::Weight, aps, units);
    match ROWS.get(aps as usize) {
        Some(row) => format!("{} ({value})", row.thing),
        None => value,
    }
}

/// A Benchmark APs table row in the chosen units.
#[derive(Debug, Clone, Serialize)]
pub struct BenchmarkRow {
    pub aps: u32,
    pub time: String,
    pub distance: String,
    pub weight: String,
    pub volume: String,
    pub money: String,
    pub information: &'static str,
}

pub fn table(units: Units) -> Vec<BenchmarkRow> {
    (0..ROWS.len() as u32)
        .map(|aps| BenchmarkRow {
            aps,
            time: value(Measure::Time, aps, units),
            distance: value(Measure::Distance, aps, units),
            weight: weight(aps, units),
            volume: value(Measure::Volume, aps, units),
            money: value(Measure::Money, aps, units),
            information: ROWS[aps as usize].information,
        })
        .collect()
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
pub fn describe_power(def: &PowerDef, aps: u32, units: Units) -> Vec<String> {
    let distance = |aps| value(Measure::Distance, aps, units);
    let mut lines = vec![];
    match effect(def.name) {
        Some(Effect::Movement) => lines.push(format!(
            "Moves {aps} APs ({}) per phase; {} APs ({}) in 1 hour",
            distance(aps), aps + HOUR_APS, distance(aps + HOUR_APS),
        )),
        Some(Effect::Leap) => lines.push(format!("Leaps {aps} APs ({})", distance(aps))),
        Some(Effect::Lift) => lines.push(format!("Moves {aps} APs of weight: {}", weight(aps, units))),
        None => {}
    }
    if let Some(range) = range_aps(def.range, aps) {
        lines.push(format!("Range {range} APs ({})", distance(range)));
    }
    lines
}

/// Plain-language meaning of an Attribute at `aps` APs.
pub fn describe_attribute(attribute: Attribute, aps: u32, units: Units) -> Option<String> {
    match attribute {
        Attribute::Str => Some(format!("Lifts {}", weight(aps, units))),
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
    use Units::*;

    #[test]
    fn imperial_uses_book_wording_then_doubles() {
        assert_eq!(value(Measure::Distance, 5, Imperial), "100 yds");
        assert_eq!(value(Measure::Distance, 20, Imperial), "1,000 miles");
        assert_eq!(value(Measure::Distance, 21, Imperial), "2,000 miles");
        assert_eq!(value(Measure::Weight, 22, Imperial), "100,000 tons");
        assert_eq!(value(Measure::Volume, 4, Imperial), "15 cu ft");
    }

    #[test]
    fn metric_uses_round_numbers_then_doubles() {
        assert_eq!(value(Measure::Distance, 5, Metric), "100 m");
        assert_eq!(value(Measure::Distance, 10, Metric), "1.5 km");
        assert_eq!(value(Measure::Distance, 21, Metric), "3,000 km");
        assert_eq!(value(Measure::Weight, 5, Metric), "500 kg");
        assert_eq!(value(Measure::Weight, 10, Metric), "25 t");
        assert_eq!(value(Measure::Weight, 22, Metric), "100,000 t");
        assert_eq!(value(Measure::Volume, 10, Metric), "30 m³");
    }

    #[test]
    fn time_and_money_ignore_units() {
        assert_eq!(value(Measure::Time, 10, Metric), "1 hour");
        assert_eq!(value(Measure::Time, 22, Metric), "4 months");
        assert_eq!(value(Measure::Time, 24, Imperial), "1.3 years");
        assert_eq!(value(Measure::Money, 60, Metric), "$2.7e19");
    }

    #[test]
    fn describes_range_and_movement() {
        assert_eq!(describe_power(power("Energy Blast").unwrap(), 10, Imperial), ["Range 10 APs (1 mile)"]);
        assert_eq!(
            describe_power(power("Flight").unwrap(), 10, Imperial),
            ["Moves 10 APs (1 mile) per phase; 20 APs (1,000 miles) in 1 hour"]
        );
        assert_eq!(
            describe_power(power("Flight").unwrap(), 10, Metric),
            ["Moves 10 APs (1.5 km) per phase; 20 APs (1,500 km) in 1 hour"]
        );
        assert_eq!(describe_power(power("Teleportation").unwrap(), 3, Metric), ["Range 10 APs (1.5 km)"]);
        assert!(describe_power(power("Invulnerability").unwrap(), 10, Metric).is_empty());
    }

    #[test]
    fn describes_strength_and_wealth() {
        assert_eq!(describe_attribute(Attribute::Str, 6, Imperial).as_deref(), Some("Lifts car (1.5 tons)"));
        assert_eq!(describe_attribute(Attribute::Str, 6, Metric).as_deref(), Some("Lifts car (1.5 t)"));
        assert_eq!(describe_attribute(Attribute::Dex, 6, Metric), None);
        assert_eq!(describe_wealth(5), "About $40,000 a year");
    }

    #[test]
    fn units_default_to_metric() {
        assert_eq!(Units::parse(None), Metric);
        assert_eq!(Units::parse(Some("imperial")), Imperial);
        assert_eq!(Units::parse(Some("nonsense")), Metric);
    }
}
