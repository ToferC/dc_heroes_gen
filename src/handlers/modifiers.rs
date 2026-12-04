//! Bonuses and limitations, edited the same way on character powers and on gadgets.
//!
//! Rows arrive as parallel form arrays (`mod_name`, `mod_level`, `mod_value`, and on gadgets
//! `mod_owner`). Miscellaneous (variable) modifiers take a size: it is stored positive for a
//! bonus and negative for a limitation, so a limitation of 2 lowers the Factor Cost by 2.

use serde::Serialize;
use tera::Context;

use crate::errors::CustomError;
use crate::rules::catalog::{self, TraitDef, Value};
use crate::rules::cost::{pick_value, Pick};

/// Largest Factor Cost change a miscellaneous bonus or limitation may make.
const MAX_MISC_FC: i32 = 10;

fn bad_request(message: impl Into<String>) -> CustomError {
    CustomError::new(400, message.into())
}

fn find(name: &str) -> Option<(&'static TraitDef, bool)> {
    catalog::bonus(name).map(|d| (d, true)).or_else(|| catalog::limitation(name).map(|d| (d, false)))
}

/// The catalog's bonus or limitation of that name, with no level or value yet.
pub(super) fn new_pick(name: &str) -> Result<Pick, CustomError> {
    to_pick(name, None, None)
}

/// A bonus or limitation from the catalog, with an optional level and, for miscellaneous ones,
/// a size (stored positive for a bonus, negative for a limitation).
pub(crate) fn to_pick(name: &str, level: Option<String>, size: Option<i32>) -> Result<Pick, CustomError> {
    let (def, bonus) = find(name).ok_or_else(|| bad_request(format!("Not a bonus or limitation: {}", name.trim())))?;
    if let Some(size) = size {
        if size.abs() > MAX_MISC_FC {
            return Err(bad_request(format!("{}: at most {MAX_MISC_FC}", def.name)));
        }
    }
    Ok(Pick {
        name: def.name.to_owned(),
        level: level.filter(|l| !l.is_empty()),
        value: size.map(|s| if bonus { s.abs() } else { -s.abs() }),
    })
}

/// Modifier rows from parallel form arrays.
pub(super) fn parse_rows(names: &[String], levels: &[String], values: &[String]) -> Result<Vec<Pick>, CustomError> {
    names.iter().enumerate()
        .map(|(i, name)| {
            let size = match values.get(i).map(|v| v.trim()).unwrap_or_default() {
                "" => None,
                text => Some(text.parse().map_err(|_| bad_request(format!("{}: enter a whole number", name.trim())))?),
            };
            to_pick(name, levels.get(i).cloned(), size)
        })
        .collect()
}

/// Row index of an action such as `remove_modifier:2`.
pub(super) fn removed_row(action: &str) -> Option<usize> {
    action.strip_prefix("remove_modifier:")?.parse().ok()
}

/// A modifier row as the cards show it.
#[derive(Serialize)]
pub(super) struct ModifierRow<'a> {
    /// Which gadget attribute or ability it belongs to (`attr:0`, `ab:1`); empty on powers.
    pub owner: String,
    pub owner_label: String,
    pub pick: &'a Pick,
    pub bonus: bool,
    pub levels: Vec<&'static str>,
    pub variable: bool,
    /// The size entered for a miscellaneous modifier, without its sign.
    pub size: Option<i32>,
    /// Factor Cost change, once complete.
    pub fc: Option<i32>,
}

pub(super) fn modifier_row<'a>(owner: String, owner_label: String, pick: &'a Pick) -> ModifierRow<'a> {
    let (def, bonus) = match find(&pick.name) {
        Some((def, bonus)) => (Some(def), bonus),
        None => (None, true),
    };
    let value = def.map(|d| d.value);
    ModifierRow {
        owner,
        owner_label,
        pick,
        bonus,
        levels: match value {
            Some(Value::Levels(levels)) => levels.iter().map(|(name, _)| *name).collect(),
            _ => vec![],
        },
        variable: matches!(value, Some(Value::Variable)),
        size: pick.value.map(i32::abs),
        fc: pick_value(pick, |name| catalog::bonus(name).or_else(|| catalog::limitation(name))).ok(),
    }
}

/// Bonus and limitation names for the "add" selectors.
pub(super) fn insert_modifier_choices(ctx: &mut Context) {
    ctx.insert("bonus_names", &catalog::BONUSES.iter().map(|d| d.name).collect::<Vec<_>>());
    ctx.insert("limitation_names", &catalog::LIMITATIONS.iter().map(|d| d.name).collect::<Vec<_>>());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn signs_miscellaneous_sizes_by_kind() {
        let rows = parse_rows(
            &strings(&["miscellaneous limitation", "Miscellaneous Bonus", "Power Burnout", "No Range"]),
            &strings(&["", "", "Serious", ""]),
            &strings(&["2", "-3", "", ""]),
        ).unwrap();
        assert_eq!(rows.iter().map(|p| (p.name.as_str(), p.level.as_deref(), p.value)).collect::<Vec<_>>(), [
            ("Miscellaneous Limitation", None, Some(-2)),
            ("Miscellaneous Bonus", None, Some(3)),
            ("Power Burnout", Some("Serious"), None),
            ("No Range", None, None),
        ]);
    }

    #[test]
    fn rejects_unknown_names_and_oversized_values() {
        assert!(parse_rows(&strings(&["Kryptonite"]), &[], &[]).is_err());
        assert!(parse_rows(&strings(&["Miscellaneous Bonus"]), &[], &strings(&["11"])).is_err());
        assert!(parse_rows(&strings(&["Miscellaneous Bonus"]), &[], &strings(&["lots"])).is_err());
        assert!(new_pick("Lethal").is_ok() && new_pick("nope").is_err());
    }

    #[test]
    fn rows_show_factor_cost_and_choices() {
        let burnout = Pick { name: "Power Burnout".into(), level: Some("Catastrophic".into()), value: None };
        let row = modifier_row(String::new(), String::new(), &burnout);
        assert_eq!((row.bonus, row.levels.len(), row.fc), (false, 3, Some(-3)));
        let misc = Pick { name: "Miscellaneous Limitation".into(), level: None, value: Some(-2) };
        let row = modifier_row(String::new(), String::new(), &misc);
        assert_eq!((row.variable, row.size, row.fc), (true, Some(2), Some(-2)));
    }
}
