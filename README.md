# DC Heroes Character Generator

<img src="static/brand/logo.png" alt="Heroes Character Generator" width="380">

Build, cost and share characters for the **DC Heroes RPG, 3rd edition**. The builder prices
every choice in Hero Points as you make it, checks it against the rules, and turns the result
into a classic stat block you can read on any screen or paste into a forum post.

## Features

- **Live Hero Point budget** — attributes, powers, skills (or individual subskills),
  advantages, drawbacks, wealth and gadgets are costed with the AP Purchase Chart as you edit,
  with an itemised breakdown and warnings for anything incomplete or over budget.
- **Gadget designer** — gadgets and Omni-Gadgets with attributes (italic or not), powers,
  skills, AV/EV/Range, Ammo, drawbacks, Reliability and Hardened Defenses, each priced live.
- **Bonuses and limitations** on powers and on gadget attributes and powers, with levels
  (e.g. Power Burnout) and sized miscellaneous modifiers, each showing its Factor Cost change.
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
  play action, with the same validation and permissions as the web app.
- **Hero gallery** — the home page shows public heroes as cards (image, name, alter ego,
  Hero Points and creator), newest first, loading 36 more as you scroll. A character without
  an image shows a shadowy figure — slight or muscular, male or female — chosen at creation.
- **Sharing** — anyone can browse and search public characters; only a character's creator
  can edit it; signed-in users can clone a public character into their own private copy.
- **Search** by name, alter ego, or any power, skill, advantage or drawback.
- **Accounts** through **Sign in with Google**, and optionally email registration with verification and password reset.
- **English and French**, **light and dark** themes, **metric or imperial** units.

## Quick start (Docker)

```sh
cp .env.example .env        # then fill in the values described under Configuration
docker compose up -d --build
curl http://localhost:8080/health    # "ok" once the database answers
```

Open <http://localhost:8080>. For plain-HTTP local use, set `ENVIRONMENT=test` in `.env`
(see [Deployment](#deployment)).

## Local development

Requirements: a recent stable Rust toolchain, PostgreSQL, and `libpq-dev` (Debian/Ubuntu).

```sh
cp .env.example .env        # point DATABASE_URL at your Postgres
cargo run                   # migrations run on startup; serves http://127.0.0.1:8080
```

- Templates are read at startup: restart after editing them.
- Translations (`i18n/*/data_docs.ftl`) and `static/` are compiled into the binary: rebuild after
  editing them (`touch src/lib.rs` if Cargo does not notice the change).
- `diesel_cli` is only needed to create new migrations; existing ones are embedded and applied
  automatically.

## Configuration

Set in `.env` (or the environment). The app refuses to start without the required ones.

| Variable | Required | Purpose |
|---|---|---|
| `COOKIE_SECRET_KEY` | yes | Signs and encrypts the session cookie; 64+ characters (`openssl rand -hex 32`) |
| `DATABASE_URL` | yes* | Postgres connection URL (*Docker Compose builds it from `POSTGRES_*`) |
| `SENDGRID_API_KEY` | no | Sends verification and password-reset emails. With `EMAIL_FROM`, turns on email registration, sign-in and password reset; without them those pages do not exist and accounts come from Google sign-in alone |
| `EMAIL_FROM` | with `SENDGRID_API_KEY` | Sender address for those emails; it must be a verified Single Sender or on an authenticated domain in SendGrid (Settings → Sender Authentication), or SendGrid rejects the email |
| `APP_URL` | no | Public address used in email links, e.g. `https://your-app.herokuapp.com`; default `http://localhost:8080` |
| `ADMIN_NAME`, `ADMIN_EMAIL`, `ADMIN_PASSWORD` | yes | Admin account created on first start (password 12+ characters). Without email, the admin signs in with the Google account for `ADMIN_EMAIL` |
| `ENVIRONMENT` | no | `production` marks the session cookie Secure (HTTPS only) and redirects requests a proxy marks as HTTP (`X-Forwarded-Proto: http`, as on Heroku) to HTTPS. Anything else also creates a demo user whose password is in the source code, so never deploy publicly without `production` |
| `HOST`, `PORT` | no | Listening address; default `127.0.0.1:8080`, or all interfaces (`0.0.0.0`) when the platform sets `PORT`, as Heroku does |
| `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB` | Docker only | Database credentials for Docker Compose; use a URL-safe password |
| `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `GOOGLE_REDIRECT_URL` | no | Enable Sign in with Google; without all three the button is hidden |

### Sign in with Google

1. In Google Cloud Console, create an OAuth client of type *Web application*.
2. Add `https://<your-domain>/auth/google/callback` as an authorized redirect URI
   (`http://localhost:8080/auth/google/callback` for local testing).
3. Set the three `GOOGLE_*` variables, with `GOOGLE_REDIRECT_URL` matching step 2.

Google accounts are matched by Google ID, then by verified email. Linking to an account whose
email was never verified clears its password, so nobody can keep an account registered under
someone else's address.

## Deployment

- The Docker image is a two-stage build: a slim Debian runtime with only `libpq5`, `libssl3`,
  CA certificates and `curl`, running as a non-root user, with a health check on `/health`
  (200 `ok`, or 503 when the database is unavailable).
- Docker Compose runs Postgres 16 with a persistent `db-data` volume and starts the app once the
  database is healthy. The database port is not exposed outside the containers.
- **Serve over HTTPS.** The image defaults to `ENVIRONMENT=production`, so the session cookie is
  only sent over HTTPS. Put a reverse proxy (Caddy, nginx) or your platform's load balancer in
  front of port 8080.
- Docker Hub rate-limits anonymous image pulls; log in or use a registry mirror in CI.

## GraphQL API

`POST /graphql` with a JSON body runs queries and mutations; `GET /graphql` opens GraphiQL to
explore the schema. Requests use the same session cookie as the web app: reads follow the
web rules (public characters for everyone, private ones for their creator), and mutations
need a signed-in creator. Non-JSON POSTs are refused.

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

Errors carry an `extensions.code`: `UNAUTHENTICATED`, `FORBIDDEN`, `NOT_FOUND` or `BAD_REQUEST`.

## Tests

```sh
cargo test                        # rules engine, stat block and model unit tests
cargo test -- --include-ignored   # plus database, HTTP access-control and Google sign-in tests
```

The ignored tests need a Postgres database and the variables in `.env`. They include an
end-to-end run of Sign in with Google against a fake identity provider that signs real ID
tokens with a test-only key (`tests/fixtures/`).

## Project layout

```
src/
  rules/       pure game rules, no database or web code
    ap.rs        AP Purchase Chart
    catalog.rs   Appendix D: attributes, powers, skills, advantages, drawbacks, modifiers
    cost.rs      character costing, linking, subskills, Initiative
    gadget.rs    gadgets, Reliability, Omni-Gadgets, laboratories
    benchmark.rs Benchmark APs and real-world descriptions (metric and imperial)
  models/      Diesel models: users, characters, traits, gadgets, stat block
  handlers/    Actix handlers: builder, characters, accounts, Google sign-in, health
  auth.rs      signed-in user extractor
templates/     Tera templates (htmx + Bootstrap)
i18n/          Fluent translations (en, fr)
migrations/    database migrations, applied at startup
tests/         database, HTTP and Google sign-in tests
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
- **Miscellaneous bonuses and limitations** — you enter their size (up to 10); limitations
  subtract it from the Factor Cost, bonuses add it. Skills take no bonuses or limitations.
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
