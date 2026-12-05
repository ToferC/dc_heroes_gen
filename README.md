# DC Heroes Character Generator

<img src="static/brand/logo.png" alt="Heroes Character Generator" width="380">

Build, cost and play characters for the **DC Heroes RPG, 3rd edition**. The builder prices
every choice in Hero Points as you make it, checks it against the rules, and turns the result
into a classic stat block you can read on any screen or paste into a forum post.

It is a single program for Windows, macOS and Linux: run it and it opens in your browser.
No account, database or internet connection is needed: page styles, scripts and fonts are
built in, and characters are saved as files on your computer.

## Features

- **Live Hero Point budget** — attributes, powers, skills (or individual subskills),
  advantages, drawbacks, wealth and gadgets are costed with the AP Purchase Chart as you edit,
  with an itemised breakdown and warnings for anything incomplete or over budget.
- **Gadget designer** — gadgets and Omni-Gadgets with attributes (italic or not), powers,
  skills, AV/EV/Range, Ammo, drawbacks, Reliability and Hardened Defenses, each priced live.
- **Bonuses and limitations** on powers and on gadget attributes and powers, with levels
  (e.g. Power Burnout), each showing its Factor Cost change. **Miscellaneous** bonuses and
  limitations cover rules the catalog can't: give them a Factor Cost change, a Base Cost
  change, or both, and a description that appears in the stat block.
- **Rules built in** — the full Appendix D catalog (168 powers, 14 skills, advantages,
  drawbacks, bonuses and limitations), linking, Factor Cost modifiers, gadget Reliability,
  Omni-Gadgets and Initiative.
- **Classic stat block** — modelled on published write-ups, with a portrait, real-world
  meanings of AP values (e.g. *Flight 10: 1.5 km per phase, 1,500 km in an hour*), and a
  **Copy stat block** button for plain text.
- **Printable play sheet** — everything needed at the table on one black-and-white page:
  attributes, damage boxes, a Hero Point tally, abilities with ranges and page references,
  equipment and a large portrait frame (blank for sketching unless the character has an image).
  Background and notes lines follow on page 2. **Print / PDF** opens it, and the browser's
  print dialog saves it as a PDF.
- **Play mode** — track damage on BODY, MIND and SPIRIT with clickable boxes (down to minus
  the Attribute, with Unconscious/Dead and similar status), and spend or gain Hero Points, in
  a column beside the character sheet that stays in view as you scroll.
- **GraphQL API** — the catalog, characters, stat blocks, cost quotes, and every builder and
  play action, with the same validation as the app.
- **Hero gallery** — the home page shows heroes as cards (image, name, alter ego and
  Hero Points), newest first, loading 36 more as you scroll. A character without an image
  shows a shadowy figure — slight or muscular, male or female — chosen at creation.
- **Character images** — upload a PNG, JPEG, GIF or WebP portrait for the gallery, sheet and
  printed sheet.
- **Export, import and duplicate** — export a character as a single JSON file, image included,
  to back it up or share it; importing one adds it as a new character; duplicating copies one
  to start a variant.
- **Search** by name, alter ego, or any power, skill, advantage or drawback.
- **English and French**, **light and dark** themes, **metric or imperial** units.

## Install and run

Download the file for your system from the
[latest release](https://github.com/ToferC/dc_heroes_gen/releases/latest), unpack it and run
`dc_heroes_gen` (`dc_heroes_gen.exe` on Windows). A console window shows the address and the
characters folder, and the app opens in your browser. Close the console (or press Ctrl+C) to
stop it.

- **macOS:** the binary is not signed, so the first time right-click it, choose **Open**, then
  **Open** again (or run `xattr -d com.apple.quarantine dc_heroes_gen`).
- **Linux:** `chmod +x dc_heroes_gen` if needed.

### Your characters

Each character is one JSON file, named after it, in:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\DC Heroes Character Generator\data\characters` |
| macOS | `~/Library/Application Support/DC-Heroes-Character-Generator/characters` |
| Linux | `~/.local/share/dcheroescharactergenerator/characters` |

Uploaded images are kept in an `images` folder inside it. Back up or sync that folder to keep
them safe. Each file is written whole and then swapped in,
so a crash never leaves half a file. To add someone else's character, use **Import** on the
Characters page: it is added as a new character and never replaces one. A file copied
straight into the folder is read the next time the app starts.

### Settings

| Variable | Purpose |
|---|---|
| `DC_HEROES_DATA` | Folder for character files, instead of the one above |
| `PORT` | Port to serve on (default: any free port). The app only listens on this computer (`127.0.0.1`) |
| `DC_HEROES_NO_BROWSER` | Set to anything to not open the browser |
| `RUST_LOG` | Logging, e.g. `info` to log each request (default `warn`) |

## Build from source

Requires a recent stable Rust toolchain.

```sh
cargo run --release
```

Templates, translations and `static/` are compiled into the binary, so it runs from any
folder; rebuild after editing them.

### Releases

Pushing a tag such as `v1.0.0` runs `.github/workflows/release.yml`, which builds for Windows,
macOS (Intel and Apple silicon) and Linux and attaches the archives to a GitHub release.

## GraphQL API

`POST /graphql` with a JSON body runs queries and mutations; `GET /graphql` opens GraphiQL to
explore the schema. Non-JSON POSTs are refused, so other web pages cannot change characters
through the local server.

```graphql
query {
  character(slug: "shadow_lass") {
    statBlock { initiative heroPoints powers text }
    conditions { track current status }
  }
  quote(build: { budget: 450, abilities: [{ kind: "Power", name: "Flight", aps: 10 }] }) {
    spent remaining warnings
  }
}

mutation {
  takeDamage(slug: "shadow_lass", track: BODY, delta: 3) { conditions { track current } }
  adjustHeroPoints(slug: "shadow_lass", delta: -5) { heroPoints }
}
```

Errors carry an `extensions.code`: `NOT_FOUND`, `BAD_REQUEST` or `INTERNAL`.

## Tests

```sh
cargo test    # rules engine and model unit tests, and the app over HTTP with a temporary folder
```

## Project layout

```
src/
  rules/       pure game rules, no database or web code
    ap.rs        AP Purchase Chart
    catalog.rs   Appendix D: attributes, powers, skills, advantages, drawbacks, modifiers
    cost.rs      character costing, linking, subskills, Initiative
    gadget.rs    gadgets, Reliability, Omni-Gadgets, laboratories
    benchmark.rs Benchmark APs and real-world descriptions (metric and imperial)
  models/      characters, traits, gadgets, stat block
  store.rs     JSON files, one per character, held in memory
  handlers/    Actix handlers: builder, characters, play, import and export
  graphql.rs   GraphQL API
  main.rs      desktop launcher: free port, browser, data folder
templates/     Tera templates (htmx + Bootstrap), compiled in
static/        images, scripts, and vendor/ (htmx, Bootstrap, MDB, Roboto), compiled in
i18n/          Fluent translations (en, fr)
tests/         the app over HTTP
docs/PLAN.md   implementation plan and roadmap
```

## Rules notes

Where the rulebook is ambiguous or inconsistent, the app follows these choices:

- **AP Purchase Chart** — encoded as its underlying rule; five printed misprints are corrected
  (see `src/rules/ap.rs`). Factor Costs above 10 cost Factor Cost 10 plus the remainder.
- **Tables over worked examples** — where an example disagrees with Appendix D (e.g. the
  Batarang's Gliding costs), the table's values are used.
- **Order of Factor Cost changes** — subskills, then linking (−2, minimum 1), then bonuses,
  limitations and gadget Reliability (minimum 1).
- **Initiative** — DEX + INT + INFL, +2 for Lightning Reflexes, +2 for Martial Artist, plus
  Superspeed APs.
- **Gadgets** — powers and skills on gadgets cannot be linked; Omni-Gadgets include Reliability.
- **Miscellaneous bonuses and limitations** — you enter a Factor Cost change (up to 10) and
  optionally a Base Cost change (up to 250); limitations subtract them, bonuses add them. The
  Base Cost does not drop below 0. Skills take no bonuses or limitations.
- **Hero Points for play** — if not set, the stat block shows Hero Points left after design.
- **Current Condition** — each of BODY, MIND and SPIRIT starts at its APs and drops with damage;
  at 0 or below the character is down (Unconscious for BODY), and at minus the APs or below it is
  critical (Dead for BODY).
- **Metric units** — rounded per AP rather than converted exactly (5 APs = 100 m, 10 APs = 1.5 km).

## Roadmap

See [docs/PLAN.md](docs/PLAN.md). Still to come: archetypes and French text for rule
descriptions.

## Licence

MIT (see `LICENSE`). DC Heroes is a trademark of its respective owners; this is a fan project and
makes no claim on any DC Heroes material.
