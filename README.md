# DC Heroes Character Generator

Build, cost and validate characters for the DC Heroes RPG, 3rd edition. See [docs/PLAN.md](docs/PLAN.md) for the roadmap.

- Actix-web, Tera templates, htmx
- Diesel + PostgreSQL
- Authentication, email verification, password reset (SendGrid)
- Fluent i18n (en/fr)

## Setup

1. Install `diesel_cli` (`cargo install diesel_cli --no-default-features --features postgres`) and `libpq-dev`.
2. Copy `.env.example` to `.env` and fill in:
   - `COOKIE_SECRET_KEY` (64+ characters)
   - `DATABASE_URL`
   - `SENDGRID_API_KEY`
   - `ADMIN_NAME`, `ADMIN_EMAIL`, `ADMIN_PASSWORD` (12+ characters)
   - `ENVIRONMENT=test`
   - Optional, for "Sign in with Google": `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET` and
     `GOOGLE_REDIRECT_URL` (`https://<your-domain>/auth/google/callback`, registered as an
     authorized redirect URI on a Google Cloud OAuth client). Without them the button is hidden.
3. `cargo run` — migrations run on startup; the app serves on `127.0.0.1:8080`.

## Tests

```sh
cargo test                     # rules engine and model unit tests
cargo test -- --include-ignored  # plus database and HTTP access-control tests (needs .env)
```

## Docker

```sh
docker compose up -d db
docker compose up --build
```
