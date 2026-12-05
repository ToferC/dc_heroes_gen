# DC Heroes 3e Character Generator — Implementation Plan

The app began as a hosted web app (Postgres, accounts) and is now a single-user desktop app
that saves characters as JSON files (phase 7); the sections below describe the original plan.

Rule figures marked **[verify]** must be checked against the 3rd edition rulebook (MFG267).

## Patterns carried over from `ed_creatures`

- Actix-web + Tera + Diesel/Postgres, htmx + Bootstrap, Fluent i18n (en/fr), auth/email/admin flows.
- Per-entity model / handler / template folders; server-rendered pages with htmx partials.
- Reusable templates applied to an entity ("masks" → archetypes).
- An `in_game` view for play tracking.

## Problems not to repeat

- Stat fields duplicated across model, insertable, form, mask and handler tuples.
- Parallel `mask_*` tables duplicating the real tables and their CRUD handlers.
- `.expect()` / `.unwrap()` in handlers, so bad input panics the request.
- "Look up the user or redirect" copy-pasted into every handler.
- N+1 queries; `println!` instead of logging; no tests.

## Architecture

```
src/
  rules/        # pure, no DB: catalog + costing engine (heavily unit-tested)
    ap.rs         AP purchase chart, Factor Cost × APs → Hero Points
    catalog.rs    static Powers/Skills/Advantages/Drawbacks data
    cost.rs       character → itemised HP breakdown + validation warnings
  models/       # Diesel persistence only
  graphql/      # async-graphql schema (queries, mutations)
  handlers/     # thin htmx/Tera handlers
  auth.rs       # CurrentUser extractor
```

- **Rules engine is pure**: `fn cost(&Character) -> CostSheet` (per-item HP, total, remaining budget, warnings). Used by the UI, the API and tests.
- **Costs are derived, never stored**, so rule fixes apply everywhere.
- **Catalog is static Rust data** (`&'static [PowerDef]`): type-checked, no seed migrations. Homebrew entries are a later DB overlay.
- **GraphQL API** (`async-graphql`): `catalog`, `character(slug)`, `characters(filter)`, `quote(input)` (cost a draft without saving), plus CRUD mutations.
- **Errors**: `CustomError: ResponseError`; handlers return `Result`, no panics.

## Data model

| Table | Key columns |
|---|---|
| `characters` | id, owner_id, slug, name, alter_ego, motivation (enum), wealth, campaign_budget, 9 attributes (`dex str body int will mind infl aura spirit`), public, timestamps |
| `traits` | id, character_id, gadget_id NULL, kind (`power`/`skill`/`advantage`/`drawback`), catalog_key, aps, subskills `text[]`, linked, modifiers `jsonb` (bonuses/limitations → factor cost delta), notes |
| `gadgets` | id, character_id, name, reliability, attributes `jsonb`, omni, hardened |
| `archetypes` | id, owner_id, name, payload `jsonb` (serialised character draft) |

- One `traits` table with a `kind` column replaces per-element tables and their `mask_*` copies.
- Archetypes are copied into a new character, not applied as deltas.
- One `Attributes` struct (`#[diesel(embed)]`) is shared by model, form and rules engine.

## Usability

- Single-page builder with tabs (Attributes, Powers, Skills, Advantages & Drawbacks, Gadgets, Background) and a sticky **Hero Point budget bar** recalculated via `hx-post /calc`.
- Searchable power picker filtered by category / link attribute, showing FC, BC, range and a live cost preview.
- Inline validation: linking, subskill vs. full skill pricing, AP limits, over-budget.
- Printable sheet, in-game tracker (current BODY/MIND/SPIRIT, Hero Points spent), clone, JSON export/import, public gallery.
- All labels via Fluent (en/fr).

## Phases

| # | Deliverable | Notes |
|---|---|---|
| 0 | **Repo hygiene** | Untrack `target/`, `.gitignore`, rename crate, update deps, port Dockerfile/compose and `ed_creatures` auth/users/i18n, remove Earthdawn/todo stubs |
| 1 | **Rules engine** | AP chart, cost functions, catalog; unit tests from rulebook examples **[verify]** |
| 2 | **Schema & models** | Migrations above; `belonging_to` grouped loading (no N+1) |
| 3 | **Builder UI** | Character CRUD, htmx builder, budget bar, validation, `CurrentUser` extractor |
| 4 | **Advanced rules** | Bonuses/limitations, gadgets (reliability, cost reduction **[verify]**), linking, training |
| 5 | **GraphQL API** | Schema, auth guard, playground at `/graphql` |
| 6 | **Sheets & play** | Printable sheet, in-game tracker, archetypes, gallery, French translations |
| 7 | **Desktop app** | One binary for Windows, macOS and Linux: opens in the browser on a free local port; JSON files replace Postgres; no accounts, so public/private and clone become duplicate, export and import; release builds from GitHub Actions. The last web version is tagged `webapp_complete` (release "Web App Complete") |
