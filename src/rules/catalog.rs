//! Character design catalog (Appendix D: Character Design Summary).
//!
//! Static, type-checked rule data. Names are the stable keys stored with a character.

use serde::{Deserialize, Serialize};

/// Default starting Hero Point budget; campaigns may set their own.
pub const DEFAULT_HERO_POINTS: u32 = 500;

/// Extra Hero Points for each of Background, Description and Personality.
pub const BACKGROUND_ELEMENT_BONUS: u32 = 15;

/// Factor Cost of Wealth (AP Purchase Chart).
pub const WEALTH_FACTOR_COST: u32 = 2;

/// Approximate annual income in dollars by APs of Wealth (index = APs).
pub const WEALTH_INCOME: [u64; 22] = [
    1_250, 2_500, 5_000, 10_000, 20_000, 40_000, 80_000, 150_000, 300_000, 500_000,
    1_000_000, 2_000_000, 4_000_000, 8_000_000, 15_000_000, 30_000_000, 50_000_000,
    100_000_000, 200_000_000, 400_000_000, 800_000_000, 1_500_000_000,
];

/// Factor Cost reduction for a Power or Skill linked to its Link Attribute.
pub const LINK_FACTOR_COST_REDUCTION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Attribute {
    Dex, Str, Body,
    Int, Will, Mind,
    Infl, Aura, Spirit,
}

impl Attribute {
    pub const ALL: [Attribute; 9] = [
        Attribute::Dex, Attribute::Str, Attribute::Body,
        Attribute::Int, Attribute::Will, Attribute::Mind,
        Attribute::Infl, Attribute::Aura, Attribute::Spirit,
    ];

    /// Action Attributes (DEX, INT, INFL) cost 7; the others cost 6.
    pub fn factor_cost(self) -> u32 {
        match self {
            Attribute::Dex | Attribute::Int | Attribute::Infl => 7,
            _ => 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Range {
    Normal,
    #[serde(rename = "Self")]
    Personal,
    Touch,
    Special,
    Varies,
    /// A fixed range in APs, e.g. "1 AP".
    Aps(u8),
    /// Power APs plus this many APs, e.g. "+5".
    Plus(u8),
}

impl Range {
    /// As printed in the rules, e.g. "Self", "1 AP", "+5".
    pub fn label(self) -> String {
        match self {
            Range::Normal => "Normal".into(),
            Range::Personal => "Self".into(),
            Range::Touch => "Touch".into(),
            Range::Special => "Special".into(),
            Range::Varies => "Varies".into(),
            Range::Aps(1) => "1 AP".into(),
            Range::Aps(n) => format!("{n} APs"),
            Range::Plus(n) => format!("+{n}"),
        }
    }
}

impl Attribute {
    /// Abbreviation as printed, e.g. "DEX".
    pub fn label(self) -> String {
        format!("{self:?}").to_uppercase()
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct PowerDef {
    pub name: &'static str,
    /// `None` for Self-Link and Omni-Power.
    pub link: Option<Attribute>,
    pub base_cost: u32,
    /// `None` for flat-cost link modifiers (Mystic Link, Self-Link).
    pub factor_cost: Option<u32>,
    pub range: Range,
    pub page: u16,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Subskill {
    pub name: &'static str,
    /// Can be attempted through Unskilled Use.
    pub unskilled: bool,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct SkillDef {
    pub name: &'static str,
    pub link: Attribute,
    pub base_cost: u32,
    pub factor_cost: u32,
    /// Can be attempted through Unskilled Use (false only for Martial Artist).
    pub unskilled: bool,
    pub subskills: &'static [Subskill],
    pub page: u16,
}

/// A Hero Point cost (advantages), bonus (drawbacks) or Factor Cost modifier
/// (bonuses, limitations).
#[derive(Debug, Clone, Copy, Serialize)]
pub enum Value {
    Fixed(i32),
    Levels(&'static [(&'static str, i32)]),
    Variable,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct TraitDef {
    pub name: &'static str,
    pub value: Value,
    pub page: u16,
}

use Attribute::*;
use Range::*;
use Value::*;

const fn p(name: &'static str, link: Attribute, base_cost: u32, factor_cost: u32, range: Range, page: u16) -> PowerDef {
    PowerDef { name, link: Some(link), base_cost, factor_cost: Some(factor_cost), range, page }
}

const fn sub(name: &'static str) -> Subskill { Subskill { name, unskilled: true } }
const fn trained(name: &'static str) -> Subskill { Subskill { name, unskilled: false } }

const fn t(name: &'static str, value: Value, page: u16) -> TraitDef { TraitDef { name, value, page } }

const SEVERITY: &[(&str, i32)] = &[("Minor", 5), ("Serious", 25), ("Catastrophic", 50)];

pub const POWERS: &[PowerDef] = &[
    p("Acid", Body, 15, 3, Normal, 43),
    p("Adaptation", Int, 100, 10, Special, 51),
    p("Air Animation", Aura, 30, 8, Normal, 66),
    p("Air Control", Int, 20, 9, Normal, 51),
    p("Air Walking", Will, 5, 2, Personal, 51),
    p("Analytical Smell/Tracking Scent", Int, 10, 4, Normal, 51),
    p("Animal Control", Infl, 25, 7, Normal, 66),
    p("Animal Mimicry", Will, 50, 5, Personal, 52),
    p("Animal Summoning", Infl, 35, 2, Normal, 66),
    p("Animate Dead", Aura, 25, 6, Normal, 66),
    p("Animate Image", Aura, 35, 7, Normal, 67),
    p("Animate Objects", Aura, 30, 6, Normal, 67),
    p("Attraction/Repulsion", Mind, 15, 4, Normal, 52),
    p("Aura of Fear", Aura, 30, 5, Normal, 67),
    p("Awareness", Infl, 5, 1, Special, 67),
    p("Bomb", Str, 20, 3, Special, 43),
    p("Broadcast Empath", Will, 20, 5, Normal, 52),
    p("Cell Rot", Will, 20, 3, Touch, 52),
    p("Chameleon", Int, 5, 3, Personal, 52),
    p("Claws", Dex, 25, 1, Touch, 43),
    p("Cling", Str, 10, 2, Touch, 43),
    p("Cold Immunity", Body, 5, 4, Personal, 43),
    p("Comprehend Languages", Mind, 5, 2, Personal, 52),
    p("Continuum Control", Will, 550, 10, Normal, 53),
    p("Control", Will, 50, 7, Normal, 53),
    p("Damage Transference", Will, 15, 5, Touch, 53),
    p("Danger Sense", Int, 25, 3, Normal, 53),
    p("Darkness", Str, 5, 7, Normal, 43),
    p("Density Increase", Will, 10, 5, Personal, 53),
    p("Detect", Int, 10, 3, Normal, 54),
    p("Digging", Str, 5, 2, Touch, 44),
    p("Dimension Travel", Aura, 500, 6, Special, 68),
    p("Directional Hearing", Int, 5, 3, Normal, 54),
    p("Disintegration", Str, 100, 4, Touch, 44),
    p("Dispersal", Will, 10, 6, Personal, 54),
    p("Dumb Luck", Infl, 200, 7, Personal, 69),
    p("Earth Animation", Aura, 25, 8, Normal, 69),
    p("Earth Control", Int, 20, 7, Normal, 54),
    p("Empathy", Will, 10, 3, Normal, 54),
    p("Enchantment", Aura, 200, 10, Normal, 69),
    p("Energy Absorption", Body, 25, 5, Personal, 44),
    p("Energy Blast", Body, 15, 3, Normal, 44),
    p("Exorcism", Spirit, 5, 3, Aps(1), 69),
    p("Extended Hearing", Int, 5, 1, Normal, 55),
    p("Extra Limb", Str, 5, 4, Personal, 44),
    p("Eye of the Cat", Aura, 20, 2, Normal, 69),
    p("Flame Animation", Aura, 25, 8, Normal, 70),
    p("Flame Being", Str, 10, 6, Personal, 44),
    p("Flame Control", Int, 10, 6, Normal, 55),
    p("Flame Immunity", Body, 5, 4, Personal, 45),
    p("Flame Project", Str, 15, 3, Normal, 45),
    p("Flash", Str, 20, 4, Normal, 45),
    p("Flight", Dex, 10, 3, Personal, 45),
    p("Fog", Str, 5, 3, Normal, 45),
    p("Force Field", Str, 30, 6, Personal, 46),
    p("Force Manipulation", Will, 75, 10, Normal, 55),
    p("Force Shield", Str, 10, 5, Normal, 46),
    p("Full Vision", Int, 5, 1, Normal, 55),
    p("Gliding", Dex, 5, 2, Personal, 46),
    p("Glue", Str, 15, 5, Normal, 46),
    p("Gravity Decrease", Int, 75, 4, Normal, 56),
    p("Gravity Increase", Int, 20, 4, Normal, 56),
    p("Growth", Str, 35, 10, Personal, 46),
    p("Heat Vision", Int, 15, 3, Normal, 56),
    p("Hypersensitive Touch", Dex, 5, 2, Touch, 46),
    p("Hypnotism", Will, 50, 6, Normal, 56),
    p("Ice Animation", Aura, 25, 8, Normal, 70),
    p("Ice Control", Int, 5, 8, Normal, 56),
    p("Ice Production", Str, 20, 10, Normal, 46),
    p("Icing", Str, 5, 5, Personal, 47),
    p("Illusion", Will, 50, 10, Normal, 56),
    p("Invisibility", Dex, 45, 4, Personal, 47),
    p("Invulnerability", Body, 5, 7, Personal, 47),
    p("Iron Will", Will, 5, 3, Personal, 57),
    p("Joined", Aura, 5, 1, Personal, 70),
    p("Jumping", Str, 5, 2, Personal, 47),
    p("Life Sense", Will, 35, 4, Normal, 57),
    p("Lightning", Str, 15, 3, Normal, 47),
    p("Magic Blast", Aura, 20, 3, Normal, 70),
    p("Magic Field", Aura, 20, 6, Personal, 70),
    p("Magic Sense", Infl, 5, 1, Normal, 70),
    p("Magic Shield", Aura, 10, 5, Normal, 70),
    p("Magnetic Control", Will, 15, 10, Normal, 57),
    p("Matter Manipulation", Int, 100, 10, Normal, 57),
    p("Mental Blast", Will, 15, 3, Normal, 57),
    p("Mental Freeze", Will, 20, 3, Normal, 58),
    p("Mental Illusion", Will, 50, 6, Normal, 58),
    p("Microscopic Vision", Int, 5, 1, Aps(0), 58),
    p("Mimic", Dex, 50, 10, Normal, 48),
    p("Mind Blank", Mind, 5, 4, Personal, 58),
    p("Mind Blast", Will, 20, 3, Normal, 58),
    p("Mind Drain", Will, 20, 8, Normal, 59),
    p("Mind Field", Will, 20, 6, Personal, 59),
    p("Mind Probe", Will, 20, 3, Normal, 59),
    p("Mind Over Matter", Mind, 15, 1, Personal, 59),
    p("Mind Shield", Will, 10, 5, Normal, 59),
    p("Molecular Chameleon", Will, 75, 10, Personal, 59),
    p("Mutation", Str, 200, 10, Touch, 48),
    p("Mystic Freeze", Aura, 25, 3, Normal, 70),
    PowerDef { name: "Mystic Link", link: Some(Aura), base_cost: 10, factor_cost: None, range: Personal, page: 65 },
    p("Neutralize", Will, 25, 4, Normal, 59),
    p("Object Awareness", Will, 20, 1, Normal, 60),
    p("Omni-Arm", Str, 10, 5, Personal, 48),
    PowerDef { name: "Omni-Power", link: None, base_cost: 500, factor_cost: Some(10), range: Varies, page: 73 },
    p("Paralysis", Str, 20, 3, Normal, 48),
    p("Personality Transfer", Will, 30, 8, Normal, 60),
    p("Phobia", Will, 15, 4, Normal, 60),
    p("Plant Control", Aura, 20, 6, Normal, 70),
    p("Plant Growth", Aura, 20, 5, Normal, 71),
    p("Poison Touch", Str, 30, 3, Touch, 48),
    p("Postcognition", Int, 15, 2, Touch, 61),
    p("Power Drain", Will, 40, 9, Normal, 61),
    p("Power Reserve", Will, 150, 10, Personal, 61),
    p("Precognition", Will, 75, 3, Personal, 61),
    p("Projectile Weapons", Str, 15, 2, Normal, 48),
    p("Pyrotechnics", Will, 15, 3, Normal, 61),
    p("Radar Sense", Int, 5, 1, Normal, 62),
    p("Radio Communication", Int, 10, 3, Plus(5), 62),
    p("Recall", Mind, 5, 1, Personal, 62),
    p("Reflection/Deflection", Will, 40, 5, Personal, 62),
    p("Regeneration", Will, 25, 8, Personal, 62),
    p("Remote Sensing", Int, 35, 4, Normal, 62),
    p("Running", Dex, 0, 2, Personal, 49),
    p("Sealed Systems", Body, 5, 5, Personal, 49),
    PowerDef { name: "Self-Link", link: None, base_cost: 50, factor_cost: None, range: Personal, page: 73 },
    p("Self Manipulation", Dex, 75, 10, Personal, 49),
    p("Sensory Block", Will, 30, 7, Normal, 63),
    p("Shade", Body, 5, 4, Personal, 49),
    p("Shape Change", Will, 35, 10, Personal, 63),
    p("Shrinking", Str, 15, 5, Personal, 49),
    p("Skin Armor", Body, 50, 5, Personal, 49),
    p("Snare", Str, 15, 4, Normal, 49),
    p("Solar Sustenance", Body, 5, 1, Personal, 49),
    p("Sonar", Int, 10, 2, Normal, 63),
    p("Sonic Beam", Str, 15, 4, Normal, 50),
    p("Sorcery", Aura, 750, 10, Varies, 71),
    p("Speak With Animals", Int, 5, 2, Aps(1), 63),
    p("Speak With Plants", Infl, 35, 5, Special, 71),
    p("Spirit Travel", Aura, 20, 2, Personal, 72),
    p("Spiritual Drain", Aura, 15, 8, Touch, 72),
    p("Split", Dex, 50, 10, Personal, 50),
    p("Stretching", Dex, 10, 6, Personal, 50),
    p("Super Breath", Str, 10, 4, Normal, 50),
    p("Super Hearing", Int, 5, 1, Plus(3), 63),
    p("Super Ventriloquism", Int, 5, 2, Normal, 63),
    p("Superspeed", Dex, 25, 5, Personal, 50),
    p("Suspension", Will, 5, 1, Personal, 63),
    p("Swimming", Str, 5, 2, Personal, 50),
    p("Systemic Antidote", Body, 5, 4, Personal, 50),
    p("Telekinesis", Will, 15, 6, Normal, 64),
    p("Telepathy", Int, 20, 4, Normal, 64),
    p("Teleportation", Will, 50, 4, Plus(7), 64),
    p("Telescopic Vision", Int, 5, 1, Special, 64),
    p("Thermal Vision", Int, 5, 1, Normal, 64),
    p("Time Travel", Will, 500, 4, Special, 64),
    p("Transmutation", Aura, 15, 8, Normal, 72),
    p("Truesight", Will, 5, 3, Normal, 65),
    p("Two-Dimensional", Dex, 75, 5, Personal, 50),
    p("Ultra Vision", Int, 10, 1, Normal, 65),
    p("Vampirism", Aura, 35, 9, Normal, 72),
    p("Vibe", Str, 20, 4, Normal, 51),
    p("Voodoo", Aura, 20, 3, Normal, 73),
    p("Warp", Will, 100, 5, Special, 65),
    p("Water Animation", Aura, 25, 8, Normal, 73),
    p("Water Control", Int, 35, 8, Normal, 65),
    p("Water Freedom", Dex, 5, 3, Personal, 51),
    p("Weather Control", Infl, 25, 8, Plus(5), 73),
    p("X-Ray Vision", Int, 15, 3, Normal, 65),
];

pub const SKILLS: &[SkillDef] = &[
    SkillDef { name: "Acrobatics", link: Dex, base_cost: 15, factor_cost: 7, unskilled: true, page: 74,
        subskills: &[sub("Climbing"), trained("Dodging"), trained("Gymnastics")] },
    SkillDef { name: "Animal Handling", link: Infl, base_cost: 5, factor_cost: 4, unskilled: true, page: 75,
        subskills: &[trained("Animal Training"), sub("Riding")] },
    SkillDef { name: "Artist", link: Infl, base_cost: 5, factor_cost: 8, unskilled: true, page: 75,
        subskills: &[trained("Actor"), trained("Dancer"), trained("Musician"), trained("Painter"),
            trained("Photographer"), trained("Sculptor"), trained("Writer")] },
    SkillDef { name: "Charisma", link: Infl, base_cost: 20, factor_cost: 6, unskilled: true, page: 76,
        subskills: &[trained("Interrogation"), trained("Intimidation"), trained("Persuasion")] },
    SkillDef { name: "Detective", link: Int, base_cost: 10, factor_cost: 7, unskilled: true, page: 76,
        subskills: &[sub("Clue Analysis"), trained("Counterfeit Recognition"), trained("Identification Systems"),
            trained("Law"), trained("Police Procedures")] },
    SkillDef { name: "Gadgetry", link: Int, base_cost: 25, factor_cost: 8, unskilled: true, page: 76,
        subskills: &[trained("Build Gadget"), sub("Identify Gadget")] },
    SkillDef { name: "Martial Artist", link: Dex, base_cost: 25, factor_cost: 6, unskilled: false, page: 77,
        subskills: &[] },
    SkillDef { name: "Medicine", link: Int, base_cost: 5, factor_cost: 6, unskilled: true, page: 77,
        subskills: &[sub("First Aid"), trained("Forensics"), trained("Medical Treatment"), trained("Surgery")] },
    SkillDef { name: "Military Science", link: Int, base_cost: 10, factor_cost: 8, unskilled: true, page: 78,
        subskills: &[sub("Camouflage"), sub("Cartography"), trained("Danger Recognition"), trained("Demolition"),
            trained("Field Command"), sub("Tracking")] },
    SkillDef { name: "Occultist", link: Infl, base_cost: 20, factor_cost: 9, unskilled: true, page: 78,
        subskills: &[trained("Create Artifact"), trained("Identify Artifact"), trained("Occult Knowledge"),
            trained("Ritual Magic"), trained("Premonition")] },
    SkillDef { name: "Scientist", link: Int, base_cost: 10, factor_cost: 5, unskilled: true, page: 80,
        subskills: &[sub("Analysis"), trained("Drawing Plans")] },
    SkillDef { name: "Thief", link: Dex, base_cost: 10, factor_cost: 8, unskilled: true, page: 80,
        subskills: &[sub("Escape Artist"), trained("Forgery"), sub("Locks and Safes"), sub("Pickpocketing"),
            trained("Security Systems"), sub("Stealth")] },
    SkillDef { name: "Vehicles", link: Dex, base_cost: 5, factor_cost: 5, unskilled: true, page: 81,
        subskills: &[sub("Air Vehicles"), sub("Land Vehicles"), trained("Space Craft"), sub("Water Vehicles")] },
    SkillDef { name: "Weaponry", link: Dex, base_cost: 5, factor_cost: 6, unskilled: true, page: 81,
        subskills: &[trained("Exotic Weapons"), sub("Firearms"), sub("Heavy Weapons"), sub("Melee Weapons"),
            sub("Missile Weapons")] },
];

/// Hero Point cost.
pub const ADVANTAGES: &[TraitDef] = &[
    t("Area Knowledge", Levels(&[("Neighborhood", 10), ("City", 20), ("State/Province", 30), ("Country", 40),
        ("Continent", 50), ("Planet", 75), ("Solar System", 100), ("Galaxy", 125), ("Space Sector", 150),
        ("Known Universe", 200)]), 32),
    t("Attractive", Fixed(15), 33),
    t("Buddy", Fixed(25), 33),
    t("Connection", Levels(&[("Low", 10), ("High", 15)]), 33),
    t("Connoisseur", Fixed(5), 33),
    t("Free Access", Fixed(10), 33),
    t("Gadget", Variable, 33),
    t("Genius", Fixed(25), 34),
    t("Gift of Gab", Fixed(20), 34),
    t("Headquarters", Levels(&[("Confined", 10), ("Expansive", 15)]), 34),
    t("Insta-Change", Fixed(5), 34),
    t("Intensive Training", Fixed(20), 34),
    t("Iron Nerves", Fixed(20), 34),
    t("Leadership", Fixed(25), 34),
    t("Lightning Reflexes", Fixed(20), 35),
    t("Luck", Fixed(15), 35),
    t("Omni-Connection", Fixed(25), 35),
    t("Pet", Variable, 35),
    t("Popularity", Fixed(20), 35),
    t("Rich Family/Friends", Fixed(15), 35),
    t("Scholar", Fixed(10), 35),
    t("Security Clearance", Levels(&[("Low", 15), ("Medium", 20), ("High", 25)]), 36),
    t("Sharp Eye", Fixed(15), 36),
    t("Miscellaneous Advantage", Levels(SEVERITY), 36),
];

/// Hero Point bonus.
pub const DRAWBACKS: &[TraitDef] = &[
    t("Age", Fixed(15), 36),
    t("Alter Ego", Levels(&[("Controllable", 25), ("Uncontrollable", 75)]), 36),
    t("Arch Enemy", Fixed(15), 37),
    t("Authority Figure", Fixed(15), 37),
    t("Dark Secret", Fixed(25), 37),
    t("Exile", Levels(&[("Voluntary", 10), ("Forced", 15)]), 37),
    t("Guilt", Fixed(50), 37),
    t("Innocent", Fixed(10), 37),
    t("Irrational Attraction/Hatred", Levels(SEVERITY), 37),
    t("Irrational Fear", Levels(SEVERITY), 38),
    t("Married", Fixed(25), 38),
    t("Mistrust", Fixed(50), 38),
    t("Physical Restriction", Levels(SEVERITY), 38),
    t("Psychological Instability", Levels(SEVERITY), 38),
    t("Public Identity", Fixed(5), 39),
    t("Rage", Levels(SEVERITY), 39),
    t("Secret Identity", Fixed(10), 39),
    t("Strange Appearance", Fixed(30), 39),
    t("Traumatic Flashbacks", Fixed(60), 40),
    t("Uncertainty", Fixed(15), 40),
    t("Unluck", Fixed(25), 40),
    t("Attack Vulnerability", Levels(&[("-1 Column Shift", 15), ("-2 Column Shifts", 25),
        ("-3 Column Shifts", 45), ("-4 Column Shifts", 65)]), 40),
    // Fatal and Loss Vulnerability bonuses are adjusted by VULNERABILITY_RANGE.
    t("Fatal Vulnerability", Levels(&[("Common", 150), ("Rare", 75)]), 41),
    t("Loss Vulnerability", Levels(&[("Group of Attributes (each)", 35), ("All Attributes", 125),
        ("All Powers", 100), ("All Skills", 100), ("All Powers and Skills", 150),
        ("All Attributes and Powers", 175), ("All Attributes and Skills", 175),
        ("All Attributes, Powers and Skills", 250)]), 41),
    t("Miscellaneous Drawback", Levels(SEVERITY), 41),
];

/// Adjustment to Fatal and Loss Vulnerability bonuses by range in APs.
pub const VULNERABILITY_RANGE: &[(u8, i32)] = &[(5, 20), (4, 10), (3, 0), (2, -10), (1, -30), (0, -50)];

/// Factor Cost modifier.
pub const BONUSES: &[TraitDef] = &[
    t("Area Effect", Fixed(1), 41),
    t("Range", Fixed(1), 42),
    t("Usable On Others", Fixed(5), 42),
    t("Miscellaneous Bonus", Variable, 42),
];

/// Factor Cost modifier.
pub const LIMITATIONS: &[TraitDef] = &[
    t("Diminishing", Fixed(-1), 42),
    t("Fatiguing", Fixed(-2), 42),
    t("Lethal", Fixed(-1), 42),
    t("No Range", Fixed(-1), 42),
    t("Power Always On", Fixed(-1), 42),
    t("Power Burnout", Levels(&[("Minor", -1), ("Serious", -2), ("Catastrophic", -3)]), 42),
    t("Power Restriction", Fixed(-1), 42),
    t("Miscellaneous Limitation", Variable, 42),
];

fn find<T>(items: &'static [T], name: &str, key: fn(&T) -> &str) -> Option<&'static T> {
    items.iter().find(|item| key(item).eq_ignore_ascii_case(name))
}

pub fn power(name: &str) -> Option<&'static PowerDef> { find(POWERS, name, |p| p.name) }
pub fn skill(name: &str) -> Option<&'static SkillDef> { find(SKILLS, name, |s| s.name) }
pub fn advantage(name: &str) -> Option<&'static TraitDef> { find(ADVANTAGES, name, |t| t.name) }
pub fn drawback(name: &str) -> Option<&'static TraitDef> { find(DRAWBACKS, name, |t| t.name) }
pub fn bonus(name: &str) -> Option<&'static TraitDef> { find(BONUSES, name, |t| t.name) }
pub fn limitation(name: &str) -> Option<&'static TraitDef> { find(LIMITATIONS, name, |t| t.name) }

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn unique<T>(items: &[T], key: fn(&T) -> &str) -> bool {
        let names: HashSet<_> = items.iter().map(key).collect();
        names.len() == items.len()
    }

    #[test]
    fn names_are_unique() {
        assert!(unique(POWERS, |p| p.name));
        assert!(unique(SKILLS, |s| s.name));
        assert!(unique(ADVANTAGES, |t| t.name));
        assert!(unique(DRAWBACKS, |t| t.name));
        assert!(unique(BONUSES, |t| t.name));
        assert!(unique(LIMITATIONS, |t| t.name));
    }

    #[test]
    fn has_every_summary_entry() {
        assert_eq!(POWERS.len(), 168);
        assert_eq!(SKILLS.len(), 14);
        assert_eq!(ADVANTAGES.len(), 24);
        assert_eq!(DRAWBACKS.len(), 25);
    }

    #[test]
    fn factor_costs_are_on_the_chart() {
        for p in POWERS {
            assert!(p.factor_cost.map_or(true, |fc| (1..=10).contains(&fc)), "{}", p.name);
        }
        for s in SKILLS {
            assert!((1..=10).contains(&s.factor_cost), "{}", s.name);
        }
    }

    #[test]
    fn subskill_counts_match_summary() {
        let counts: Vec<_> = SKILLS.iter().map(|s| s.subskills.len()).collect();
        assert_eq!(counts, [3, 2, 7, 3, 5, 2, 0, 4, 6, 5, 2, 6, 4, 5]);
    }

    #[test]
    fn looks_up_by_name_ignoring_case() {
        let flight = power("flight").unwrap();
        assert_eq!((flight.link, flight.base_cost, flight.factor_cost), (Some(Dex), 10, Some(3)));
        assert_eq!(skill("Gadgetry").unwrap().base_cost, 25);
        assert!(matches!(drawback("Secret Identity").unwrap().value, Fixed(10)));
        assert!(matches!(limitation("Fatiguing").unwrap().value, Fixed(-2)));
        assert!(power("Kryptonite").is_none());
    }

    #[test]
    fn action_attributes_cost_more() {
        let costs: Vec<_> = Attribute::ALL.iter().map(|a| a.factor_cost()).collect();
        assert_eq!(costs, [7, 6, 6, 7, 6, 6, 7, 6, 6]);
    }
}
