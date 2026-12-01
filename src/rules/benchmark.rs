//! Benchmark APs: what an AP value means in the real world.
//!
//! Each AP doubles the previous value. Beyond the table (20 APs), values keep doubling
//! from the 20 AP row. AP equations: Distance = Speed + Time; a phase is 4 seconds (0 APs
//! of time) and an hour is 10 APs of time.
//!
//! Imperial values use the book's wording; metric values are converted from the same
//! quantities.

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

/// One row of the Benchmark APs table. Quantities are in feet, pounds and cubic feet.
#[derive(Debug, Clone, Copy)]
struct Row {
    time: &'static str,
    distance: &'static str,
    feet: f64,
    thing: &'static str,
    weight: &'static str,
    pounds: f64,
    volume: &'static str,
    cubic_feet: f64,
    money: &'static str,
    information: &'static str,
}

const MILE: f64 = 5_280.0;
const TON: f64 = 2_000.0;

#[allow(clippy::too_many_arguments)]
const fn r(
    time: &'static str, distance: &'static str, feet: f64, thing: &'static str, weight: &'static str,
    pounds: f64, volume: &'static str, cubic_feet: f64, money: &'static str, information: &'static str,
) -> Row {
    Row { time, distance, feet, thing, weight, pounds, volume, cubic_feet, money, information }
}

/// Indexed by APs.
const ROWS: [Row; 21] = [
    r("4 seconds", "10 ft", 10.0, "sack of grain", "50 lbs", 50.0, "1 cu ft", 1.0, "$25", "paragraph"),
    r("8 seconds", "20 ft", 20.0, "human child", "100 lbs", 100.0, "2 cu ft", 2.0, "$50", "typed page"),
    r("16 seconds", "40 ft", 40.0, "human adult", "180 lbs", 180.0, "4 cu ft", 4.0, "$100", "2 typed pages"),
    r("32 seconds", "80 ft", 80.0, "lion", "400 lbs", 400.0, "8 cu ft", 8.0, "$200", "1,000 words"),
    r("1 minute", "150 ft", 150.0, "10' high tree", "700 lbs", 700.0, "15 cu ft", 15.0, "$400", "chapter from a book"),
    r("2 minutes", "100 yds", 300.0, "grizzly bear", "1/2 ton", 0.5 * TON, "30 cu ft", 30.0, "$800", "term paper"),
    r("4 minutes", "200 yds", 600.0, "car", "1.5 tons", 1.5 * TON, "60 cu ft", 60.0, "$1,500", "short story"),
    r("8 minutes", "1/8 mile", MILE / 8.0, "elephant", "3 tons", 3.0 * TON, "125 cu ft", 125.0, "$3,000", "64K memory"),
    r("16 minutes", "1/4 mile", MILE / 4.0, "semi truck", "6.5 tons", 6.5 * TON, "250 cu ft", 250.0, "$6,000", "novella"),
    r("32 minutes", "1/2 mile", MILE / 2.0, "light tank", "12.5 tons", 12.5 * TON, "500 cu ft", 500.0, "$12,500", "paperback novel"),
    r("1 hour", "1 mile", MILE, "DC-9 airplane", "25 tons", 25.0 * TON, "1,000 cu ft", 1e3, "$25,000", "elementary textbook"),
    r("2 hours", "2 miles", 2.0 * MILE, "battle tank", "40 tons", 40.0 * TON, "2,000 cu ft", 2e3, "$50,000", "1 megabyte memory"),
    r("4 hours", "4 miles", 4.0 * MILE, "blue whale", "60 tons", 60.0 * TON, "4,000 cu ft", 4e3, "$100,000", "Tolstoy's \"War and Peace\""),
    r("8 hours", "8 miles", 8.0 * MILE, "Boeing 747", "110 tons", 110.0 * TON, "8,000 cu ft", 8e3, "$200,000", ""),
    r("16 hours", "16 miles", 16.0 * MILE, "C-5A Galaxy", "240 tons", 240.0 * TON, "15,000 cu ft", 15e3, "$400,000", ""),
    r("1 day", "30 miles", 30.0 * MILE, "freighter", "450 tons", 450.0 * TON, "32,000 cu ft", 32e3, "$800,000", "1 year of DC Comics"),
    r("2 days", "60 miles", 60.0 * MILE, "destroyer", "900 tons", 900.0 * TON, "65,000 cu ft", 65e3, "$1,500,000", "set of encyclopedias"),
    r("5 days", "125 miles", 125.0 * MILE, "small building", "1,800 tons", 1_800.0 * TON, "130,000 cu ft", 130e3, "$3,000,000", "Oxford English Dictionary"),
    r("1 week", "250 miles", 250.0 * MILE, "loaded train", "3,800 tons", 3_800.0 * TON, "260,000 cu ft", 260e3, "$6,000,000", ""),
    r("2 weeks", "500 miles", 500.0 * MILE, "battleship", "12,500 tons", 12_500.0 * TON, "500,000 cu ft", 500e3, "$12,000,000", ""),
    r("1 month", "1,000 miles", 1_000.0 * MILE, "submarine", "25,000 tons", 25_000.0 * TON, "1,000,000 cu ft", 1e6, "$25,000,000", ""),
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

/// `value` in the largest unit it reaches: units are (size in base units, name), ascending.
fn scaled(value: f64, units: &[(f64, &str)]) -> String {
    let (size, name) = units.iter().rev().find(|(size, _)| value >= *size).unwrap_or(&units[0]);
    format!("{} {name}", amount(value / size))
}

fn metric(measure: Measure, quantity: f64) -> String {
    match measure {
        Measure::Distance => scaled(quantity * 0.3048, &[(1.0, "m"), (1_000.0, "km")]),
        Measure::Weight => scaled(quantity * 0.453_592, &[(1.0, "kg"), (1_000.0, "t")]),
        Measure::Volume => scaled(quantity * 28.316_8, &[(1.0, "L"), (1_000.0, "m³")]),
        Measure::Time | Measure::Money => unreachable!("not a physical quantity"),
    }
}

/// Quantity in feet, pounds or cubic feet, doubling beyond the table.
fn quantity(measure: Measure, aps: u32) -> f64 {
    let pick = |row: &Row| match measure {
        Measure::Distance => row.feet,
        Measure::Weight => row.pounds,
        _ => row.cubic_feet,
    };
    match ROWS.get(aps as usize) {
        Some(row) => pick(row),
        None => pick(&ROWS[20]) * 2f64.powi(aps as i32 - 20),
    }
}

fn imperial_beyond(measure: Measure, aps: u32) -> String {
    let q = quantity(measure, aps);
    match measure {
        Measure::Distance => format!("{} miles", number(q / MILE)),
        Measure::Weight => format!("{} tons", number(q / TON)),
        _ => format!("{} cu ft", number(q)),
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
    let row = ROWS.get(aps as usize);
    match (measure, units, row) {
        (Measure::Time, _, Some(row)) => row.time.to_owned(),
        (Measure::Time, _, None) => time_beyond(aps),
        (Measure::Money, _, Some(row)) => row.money.to_owned(),
        (Measure::Money, _, None) => format!("${}", number(25e6 * 2f64.powi(aps as i32 - 20))),
        (_, Units::Metric, _) => metric(measure, quantity(measure, aps)),
        (Measure::Distance, Units::Imperial, Some(row)) => row.distance.to_owned(),
        (Measure::Weight, Units::Imperial, Some(row)) => row.weight.to_owned(),
        (Measure::Volume, Units::Imperial, Some(row)) => row.volume.to_owned(),
        (_, Units::Imperial, None) => imperial_beyond(measure, aps),
    }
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
    fn metric_converts_the_same_quantities() {
        assert_eq!(value(Measure::Distance, 0, Metric), "3 m");
        assert_eq!(value(Measure::Distance, 10, Metric), "1.6 km");
        assert_eq!(value(Measure::Distance, 20, Metric), "1,609 km");
        assert_eq!(value(Measure::Weight, 2, Metric), "82 kg");
        assert_eq!(value(Measure::Weight, 6, Metric), "1.4 t");
        assert_eq!(value(Measure::Volume, 0, Metric), "28 L");
        assert_eq!(value(Measure::Volume, 10, Metric), "28 m³");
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
            ["Moves 10 APs (1.6 km) per phase; 20 APs (1,609 km) in 1 hour"]
        );
        assert_eq!(describe_power(power("Teleportation").unwrap(), 3, Metric), ["Range 10 APs (1.6 km)"]);
        assert!(describe_power(power("Invulnerability").unwrap(), 10, Metric).is_empty());
    }

    #[test]
    fn describes_strength_and_wealth() {
        assert_eq!(describe_attribute(Attribute::Str, 6, Imperial).as_deref(), Some("Lifts car (1.5 tons)"));
        assert_eq!(describe_attribute(Attribute::Str, 6, Metric).as_deref(), Some("Lifts car (1.4 t)"));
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
