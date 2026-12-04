//! Database round trip. Needs a Postgres `DATABASE_URL` and the admin env vars:
//! `cargo test -- --ignored`

use dc_heroes_gen::database;
use dc_heroes_gen::generate_unique_code;
use dc_heroes_gen::models::*;
use dc_heroes_gen::rules::catalog::Attribute;
use dc_heroes_gen::rules::condition::Track;
use dc_heroes_gen::rules::cost::Pick;
use dc_heroes_gen::rules::gadget::{Gadget, GadgetAttribute, GadgetDesign};

#[test]
#[ignore]
fn character_round_trip() {
    dotenv::dotenv().ok();
    database::init();

    let code = generate_unique_code(8, false).to_lowercase();
    let user = User::create(UserData {
        user_name: code.clone(),
        email: format!("{code}@example.com"),
        password: "CORRECTHORSEBATTERY".to_owned(),
        validated: true,
        role: UserRole::User,
    })
    .unwrap();

    let mut data = CharacterData::new("Pulsar");
    data.attributes.body = 5;
    let pulsar = Character::create(user.id, &data).unwrap();
    let twin = Character::create(user.id, &data).unwrap();
    assert_ne!(pulsar.slug, twin.slug, "slugs are unique");

    let blast = TraitData {
        aps: 8,
        modifiers: Json(vec![Pick { name: "No Range".into(), ..Default::default() }]),
        ..TraitData::new(TraitKind::Power, "Energy Blast")
    };
    let secret = TraitData::new(TraitKind::Drawback, "Secret Identity");
    let blast_row = Trait::create(pulsar.id, &blast).unwrap();
    Trait::create(pulsar.id, &secret).unwrap();
    let law = TraitData { aps: 4, subskills: vec!["Law".into()], ..TraitData::new(TraitKind::Skill, "Detective") };
    Trait::create(pulsar.id, &law).unwrap();
    let vest = GadgetDesign::Standard(Gadget {
        name: "Vest".into(), reliability: 5, taken_away: true,
        attributes: vec![GadgetAttribute { attribute: Attribute::Body, aps: 4, italic: true, modifiers: vec![] }],
        ..Default::default()
    });
    CharacterGadget::create(pulsar.id, vest.clone()).unwrap();

    let sheet = CharacterSheet::load(&pulsar.slug).unwrap();
    assert_eq!(sheet.traits.len(), 3);
    assert_eq!(sheet.traits[0].data, blast, "modifiers survive JSONB");
    assert_eq!(sheet.gadgets[0].design.0, vest, "gadget design survives JSONB");
    // Energy Blast 8 APs at FC 3 − 1 = 2: 15 + 20; Detective (Law) 4 APs at FC 3: 9 + 10;
    // Secret Identity −10; Vest BODY 4 at FC 8: 24 ÷ 4 = 6.
    let sheet_cost = sheet.cost();
    assert_eq!(sheet_cost.items.iter().skip(9).map(|i| i.hero_points).collect::<Vec<_>>(), [35, 19, -10, 6, 0]);

    Trait::update(blast_row.id, &TraitData { linked: true, ..blast }).unwrap();
    data.background = "Street thug turned hero.".into();
    Character::update(pulsar.id, &data).unwrap();
    let sheet = CharacterSheet::load(&pulsar.slug).unwrap();
    assert!(sheet.traits[0].data.linked);
    assert_eq!(sheet.cost().budget, 515);

    let sheets = CharacterSheet::load_all(Character::for_owner(user.id).unwrap()).unwrap();
    assert_eq!(sheets.iter().map(|s| s.traits.len() + s.gadgets.len()).sum::<usize>(), 4);

    User::delete(user.id).unwrap();
    assert!(Character::get_by_id(pulsar.id).is_err(), "characters cascade with their owner");
}

#[test]
#[ignore]
fn design_changes_update_the_character_but_play_does_not() {
    dotenv::dotenv().ok();
    database::init();

    let code = generate_unique_code(8, false).to_lowercase();
    let user = User::create(UserData {
        user_name: code.clone(),
        email: format!("{code}@example.com"),
        password: "CORRECTHORSEBATTERY".to_owned(),
        validated: true,
        role: UserRole::User,
    })
    .unwrap();
    let hero = Character::create(user.id, &CharacterData::new("Tempo")).unwrap();
    let updated = || Character::get_by_id(hero.id).unwrap().updated_at;
    assert_eq!(hero.created_at, hero.updated_at);

    let flight = Trait::create(hero.id, &TraitData::new(TraitKind::Power, "Flight")).unwrap();
    let after_add = updated();
    assert!(after_add > hero.updated_at, "adding a trait updates the character");

    Character::set_damage(hero.id, Track::Body, 2).unwrap();
    Character::set_hero_points(hero.id, 10).unwrap();
    assert_eq!(updated(), after_add, "play leaves it alone");

    Trait::delete(flight.id).unwrap();
    assert!(updated() > after_add, "removing a trait updates the character");
    assert_eq!(Character::get_by_id(hero.id).unwrap().created_at, hero.created_at);

    Character::delete(hero.id).unwrap();
    User::delete(user.id).ok();
}
