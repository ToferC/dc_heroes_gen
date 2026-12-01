//! Database round trip. Needs a Postgres `DATABASE_URL` and the admin env vars:
//! `cargo test -- --ignored`

use dc_heroes_gen::database;
use dc_heroes_gen::generate_unique_code;
use dc_heroes_gen::models::*;
use dc_heroes_gen::rules::cost::Pick;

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
        modifiers: Modifiers(vec![Pick { name: "No Range".into(), ..Default::default() }]),
        ..TraitData::new(TraitKind::Power, "Energy Blast")
    };
    let secret = TraitData::new(TraitKind::Drawback, "Secret Identity");
    let blast_row = Trait::create(pulsar.id, &blast).unwrap();
    Trait::create(pulsar.id, &secret).unwrap();

    let sheet = CharacterSheet::load(&pulsar.slug).unwrap();
    assert_eq!(sheet.traits.len(), 2);
    assert_eq!(sheet.traits[0].data, blast, "modifiers survive JSONB");
    // Energy Blast 8 APs at FC 3 − 1 = 2: 15 + 20; Secret Identity −10.
    let sheet_cost = sheet.cost();
    assert_eq!(sheet_cost.items.iter().skip(9).map(|i| i.hero_points).collect::<Vec<_>>(), [35, -10, 0]);

    Trait::update(blast_row.id, &TraitData { linked: true, ..blast }).unwrap();
    data.background = "Street thug turned hero.".into();
    Character::update(pulsar.id, &data).unwrap();
    let sheet = CharacterSheet::load(&pulsar.slug).unwrap();
    assert!(sheet.traits[0].data.linked);
    assert_eq!(sheet.cost().budget, 515);

    let sheets = CharacterSheet::load_all(Character::for_owner(user.id).unwrap()).unwrap();
    assert_eq!(sheets.iter().map(|s| s.traits.len()).sum::<usize>(), 2);

    User::delete(user.id).unwrap();
    assert!(Character::get_by_id(pulsar.id).is_err(), "characters cascade with their owner");
}
