# English Teaching Platform

Full Rust web platform for an IELTS tutor and adult students.

## Current workspace

- `backend/` — Axum HTTP API.
- `frontend/` — Leptos WebAssembly web interface.
- `docker-compose.yml` — PostgreSQL development service for OrbStack/Docker.
- `BRD.md` — business requirements.
- `requirement.md` — machine and development requirements.

## Run PostgreSQL

```bash
docker compose up -d postgres
```

The backend applies SQLx migrations automatically when it starts. Migrations are stored in `backend/migrations/`.

The current schema includes users, teacher and student profiles, curriculum proposals, approved curricula, courses, lessons, and enrollments.

## Run the backend

```bash
cargo run -p english-platform-backend
```

The health endpoint is available at `http://localhost:3000/api/health`.

It verifies both the backend process and its PostgreSQL connection.

## Check the frontend

```bash
cargo check -p english-platform-frontend --target wasm32-unknown-unknown
```

The Leptos serving workflow will be added after the initial application shell and routing are confirmed.
