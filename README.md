# English Teaching Platform

Full Rust web platform for an IELTS tutor and adult students.

## Current workspace

- `backend/` — Axum HTTP API.
- `frontend/` — Leptos WebAssembly web interface.
- `docker-compose.yml` — PostgreSQL development service for OrbStack/Docker.
- `BRD.md` — business requirements.
- `requirement.md` — machine and development requirements.
- `PROJECT_STATUS.md` — current project decisions, implementation status, and working context.

## Run PostgreSQL

```bash
docker compose up -d postgres
```

The backend applies SQLx migrations automatically when it starts. Migrations are stored in `backend/migrations/`.

Set a long, randomly generated `JWT_SECRET` before running outside local development. The backend refuses to start without it unless `APP_ENV=development`; in development mode it generates a temporary secret for the current process.

The current schema includes users, teacher and student profiles, curriculum proposals, approved curricula, courses, lessons, and enrollments.

## Run the backend

Start the backend from the repository root after PostgreSQL is ready. For local development, set `APP_ENV=development`; this allows the backend to generate a temporary JWT secret when `JWT_SECRET` is unset. The default database URL matches the PostgreSQL credentials in `docker-compose.yml`.

```bash
APP_ENV=development cargo run -p english-platform-backend
```

Keep this terminal open while using the frontend. The health endpoint is available at `http://localhost:3000/api/health` and verifies both the backend process and its PostgreSQL connection.

It verifies both the backend process and its PostgreSQL connection.

## Authentication

Public student registration:

```bash
curl -X POST http://localhost:3000/api/auth/register \
  -H 'Content-Type: application/json' \
  -d '{"email":"student@example.com","password":"password123","display_name":"Example Student"}'
```

The response contains a bearer token. Send it to protected endpoints with:

```text
Authorization: Bearer <token>
```

The MVP creates public registrations with the `student` role. Teacher and admin roles are stored in the database and are not selectable during public registration.

## Teacher course API

The teacher course-management API requires a bearer token for a user with the `teacher` role:

```text
GET  /api/teacher/courses
POST /api/teacher/courses
```

The Leptos frontend contains the teacher course-management screen and the student learning workspace. Student accounts can view their active enrollments and open each course to see its published lesson sequence.

Student course API:

```text
GET /api/student/courses
GET /api/student/courses/:course_id
```

## Run the frontend

Install Trunk once if it is not already available:

    cargo install trunk
    rustup target add wasm32-unknown-unknown

In a separate terminal, start the Leptos browser development server:

```bash
cd frontend
trunk serve --open
```

Keep this terminal open too. The browser application is served at http://127.0.0.1:8080 and calls the backend on port 3000. Log in with a user from the authentication API. Teacher accounts are routed to course management and student accounts are routed to the learning workspace. Stop either server with `Ctrl+C` in its terminal.

## Check the frontend

```bash
cargo check -p english-platform-frontend --target wasm32-unknown-unknown
```
