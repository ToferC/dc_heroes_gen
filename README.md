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
cp .env.example .env      # set COOKIE_SECRET_KEY, SENDGRID_API_KEY, ADMIN_*, POSTGRES_PASSWORD
docker compose up -d --build
curl http://localhost:8080/health   # "ok" once the database answers
```

- The image is a two-stage build: a small Debian runtime with only `libpq5`, `libssl3`,
  CA certificates and `curl`, running as a non-root user with a health check on `/health`.
- Migrations run automatically at startup; Postgres data lives in the `db-data` volume.
- The image defaults to `ENVIRONMENT=production`, which marks the session cookie Secure:
  serve it behind HTTPS (a reverse proxy or your platform's load balancer). For plain-HTTP
  local testing set `ENVIRONMENT=test` in `.env`.
- `HOST` and `PORT` choose the listening address (the image uses `0.0.0.0:8080`).
