//! Bonuses and limitations, edited the same way on character powers and on gadgets.
//!
//! Rows arrive as parallel form arrays (`mod_name`, `mod_level`, `mod_value`, `mod_base`,
//! `mod_note`, and on gadgets `mod_owner`). Miscellaneous (variable) modifiers take a Factor
//! Cost size, an optional Base Cost size and a note. Sizes are stored positive for a bonus and
//! negative for a limitation, so a limitation of 2 lowers the Factor Cost by 2.

use serde::Serialize;
use tera::Context;

use crate::errors::CustomError;
use crate::rules::catalog::{self, TraitDef, Value};
use crate::rules::cost::{pick_value, Pick, MAX_MISC_BASE_COST, MAX_MISC_FACTOR_COST, MAX_MODIFIER_NOTE};

fn bad_request(message: impl Into<String>) -> CustomError {
    CustomError::new(400, message.into())
}

fn find(name: &str) -> Option<(&'static TraitDef, bool)> {
    catalog::bonus(name).map(|d| (d, true)).or_else(|| catalog::limitation(name).map(|d| (d, false)))
}

/// The catalog's bonus or limitation of that name, with no level or value yet.
pub(super) fn new_pick(name: &str) -> Result<Pick, CustomError> {
    to_pick(name, MiscFields::default())
}

/// What a bonus or limitation row may set besides its name. Only miscellaneous ones keep the
/// sizes and note.
#[derive(Debug, Default)]
pub(crate) struct MiscFields {
    pub level: Option<String>,
    /// Factor Cost change.
    pub size: Option<i32>,
    /// Base Cost change.
    pub base: Option<i32>,
    pub note: Option<String>,
}

/// A bonus or limitation from the catalog. Sizes are stored positive for a bonus, negative
/// for a limitation; a miscellaneous one with only a Base Cost change has a Factor Cost change of 0.
pub(crate) fn to_pick(name: &str, fields: MiscFields) -> Result<Pick, CustomError> {
    let (def, bonus) = find(name).ok_or_else(|| bad_request(format!("Not a bonus or limitation: {}", name.trim())))?;
    let signed = |size: i32| if bonus { size.abs() } else { -size.abs() };
    let within = |label: &str, size: Option<i32>, max: i32| match size {
        Some(size) if size.abs() > max => Err(bad_request(format!("{}: {label} change at most {max}", def.name))),
        _ => Ok(size.map(signed)),
    };
    let level = fields.level.filter(|l| !l.is_empty());
    if !matches!(def.value, Value::Variable) {
        return Ok(Pick { name: def.name.to_owned(), level, ..Default::default() });
    }
    let note = fields.note.unwrap_or_default().trim().to_owned();
    if note.chars().count() > MAX_MODIFIER_NOTE {
        return Err(bad_request(format!("{}: the description is limited to {MAX_MODIFIER_NOTE} characters", def.name)));
    }
    let base_cost = within("Base Cost", fields.base, MAX_MISC_BASE_COST)?.filter(|b| *b != 0);
    let value = within("Factor Cost", fields.size, MAX_MISC_FACTOR_COST)?.or(base_cost.map(|_| 0));
    Ok(Pick { name: def.name.to_owned(), level, value, base_cost, note })
}

/// The form arrays of bonus and limitation rows.
pub(super) struct Columns<'a> {
    pub names: &'a [String],
    pub levels: &'a [String],
    pub values: &'a [String],
    pub bases: &'a [String],
    pub notes: &'a [String],
}

/// Modifier rows from parallel form arrays.
pub(super) fn parse_rows(columns: Columns) -> Result<Vec<Pick>, CustomError> {
    let number = |values: &[String], i: usize, name: &str| match values.get(i).map(|v| v.trim()).unwrap_or_default() {
        "" => Ok(None),
        text => text.parse().map(Some).map_err(|_| bad_request(format!("{}: enter a whole number", name.trim()))),
    };
    columns.names.iter().enumerate()
        .map(|(i, name)| to_pick(name, MiscFields {
            level: columns.levels.get(i).cloned(),
            size: number(columns.values, i, name)?,
            base: number(columns.bases, i, name)?,
            note: columns.notes.get(i).cloned(),
        }))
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
    /// The sizes entered for a miscellaneous modifier, without their signs.
    pub size: Option<i32>,
    pub base_size: Option<i32>,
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
        base_size: pick.base_cost.map(i32::abs),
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

    fn parse(names: &[&str], levels: &[&str], values: &[&str], bases: &[&str], notes: &[&str]) -> Result<Vec<Pick>, CustomError> {
        let [names, levels, values, bases, notes] = [names, levels, values, bases, notes].map(strings);
        parse_rows(Columns { names: &names, levels: &levels, values: &values, bases: &bases, notes: &notes })
    }

    #[test]
    fn signs_miscellaneous_sizes_by_kind() {
        let rows = parse(
            &["miscellaneous limitation", "Miscellaneous Bonus", "Power Burnout", "No Range"],
            &["", "", "Serious", ""],
            &["2", "-3", "", ""],
            &[], &[],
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
        assert!(parse(&["Kryptonite"], &[], &[], &[], &[]).is_err());
        assert!(parse(&["Miscellaneous Bonus"], &[], &["11"], &[], &[]).is_err());
        assert!(parse(&["Miscellaneous Bonus"], &[], &["lots"], &[], &[]).is_err());
        assert!(parse(&["Miscellaneous Bonus"], &[], &[""], &["251"], &[]).is_err());
        assert!(parse(&["Miscellaneous Bonus"], &[], &[""], &[""], &[&"x".repeat(201)]).is_err());
        assert!(new_pick("Lethal").is_ok() && new_pick("nope").is_err());
    }

    #[test]
    fn miscellaneous_rows_keep_base_cost_and_note_and_others_drop_them() {
        let rows = parse(
            &["Miscellaneous Limitation", "Miscellaneous Bonus", "No Range"],
            &["", "", ""],
            &["", "1", ""],
            &["10", "", "5"],
            &["  Only at night ", "", "ignored"],
        ).unwrap();
        assert_eq!(rows[0], Pick { name: "Miscellaneous Limitation".into(), value: Some(0), base_cost: Some(-10), note: "Only at night".into(), ..Default::default() });
        assert_eq!((rows[1].value, rows[1].base_cost), (Some(1), None));
        assert_eq!(rows[2], Pick { name: "No Range".into(), ..Default::default() });
    }

    #[test]
    fn rows_show_factor_cost_and_choices() {
        let burnout = Pick { name: "Power Burnout".into(), level: Some("Catastrophic".into()), value: None, ..Default::default() };
        let row = modifier_row(String::new(), String::new(), &burnout);
        assert_eq!((row.bonus, row.levels.len(), row.fc), (false, 3, Some(-3)));
        let misc = Pick { name: "Miscellaneous Limitation".into(), level: None, value: Some(-2), ..Default::default() };
        let row = modifier_row(String::new(), String::new(), &misc);
        assert_eq!((row.variable, row.size, row.fc), (true, Some(2), Some(-2)));
    }
}
