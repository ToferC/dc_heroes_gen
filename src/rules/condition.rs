//! Current Condition in play: each Resistance Attribute (BODY, MIND, SPIRIT) has a track that
//! starts at its APs and drops by the RAPs of damage taken. At 0 or less the character is down;
//! at minus its APs or less, the condition is critical (for BODY, death).

use serde::{Deserialize, Serialize};

use super::catalog::Attribute;

/// Most boxes shown on one track.
const MAX_BOXES: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Track {
    Body,
    Mind,
    Spirit,
}

impl Track {
    pub const ALL: [Track; 3] = [Track::Body, Track::Mind, Track::Spirit];

    pub fn attribute(self) -> Attribute {
        match self {
            Track::Body => Attribute::Body,
            Track::Mind => Attribute::Mind,
            Track::Spirit => Attribute::Spirit,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Status {
    Unharmed,
    Hurt,
    /// Current Condition 0 or less.
    Down,
    /// Current Condition at minus the Attribute's APs or less.
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Condition {
    pub track: Track,
    pub label: String,
    pub aps: u32,
    pub damage: u32,
    pub current: i64,
    pub status: Status,
    /// Damage boxes to show: down to minus the APs.
    pub boxes: u32,
}

pub fn condition(track: Track, aps: u32, damage: u32) -> Condition {
    let current = i64::from(aps) - i64::from(damage);
    let status = match current {
        _ if damage == 0 => Status::Unharmed,
        c if c > 0 => Status::Hurt,
        c if c > -i64::from(aps) => Status::Down,
        _ => Status::Critical,
    };
    Condition {
        track,
        label: track.attribute().label(),
        aps,
        damage,
        current,
        status,
        boxes: (aps.saturating_mul(2)).max(damage).clamp(1, MAX_BOXES),
    }
}

/// Damage after clicking box `n` (1-based): fills up to it, or clears it if it is the last
/// filled box.
pub fn toggle(damage: u32, n: u32) -> u32 {
    if n == damage { n.saturating_sub(1) } else { n }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_follows_current_condition() {
        let status = |damage| condition(Track::Body, 5, damage).status;
        assert_eq!([status(0), status(3), status(5), status(9), status(10)],
            [Status::Unharmed, Status::Hurt, Status::Down, Status::Down, Status::Critical]);
        assert_eq!(condition(Track::Mind, 5, 7).current, -2);
    }

    #[test]
    fn shows_boxes_down_to_minus_aps() {
        assert_eq!(condition(Track::Spirit, 4, 0).boxes, 8);
        assert_eq!(condition(Track::Spirit, 0, 0).boxes, 1);
        assert_eq!(condition(Track::Spirit, 4, 12).boxes, 12, "extra damage stays visible");
        assert_eq!(condition(Track::Body, 50, 0).boxes, 60);
    }

    #[test]
    fn clicking_the_last_filled_box_clears_it() {
        assert_eq!(toggle(3, 5), 5);
        assert_eq!(toggle(3, 1), 1);
        assert_eq!(toggle(3, 3), 2);
        assert_eq!(toggle(0, 1), 1);
    }
}
