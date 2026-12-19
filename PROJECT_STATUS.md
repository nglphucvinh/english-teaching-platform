# Project Status and Working Memory

## English Teaching Platform

**Last updated:** 19 December 2026  
**Current branch:** `main`  
**Technology direction:** Full Rust  
**Current phase:** Initial backend foundation and authentication

This document records the project decisions and implementation context established so far.

## 1. Product Direction

The initial product is for one independent English tutor and their adult students.

The platform is focused on IELTS preparation through:

- Structured courses.
- IELTS exams.
- Mock exams.
- Lesson materials.
- Assignments and feedback.
- Progress tracking.
- Calendar-based teaching and study planning.

The first release is free and web-only. Mobile support, payments, subscriptions, parent access, and teacher marketplaces are future considerations.

## 2. Teaching Model

- Offline/in-person teaching support is the first priority.
- Current one-to-one online lessons may continue using Google Meet.
- The MVP stores Google Meet links on calendar events when needed.
- Built-in live video classes are deferred.
- The platform should support long-form courses, including courses of approximately 16 months.

## 3. Curriculum Model

The teacher can propose a course structure, content, duration, objectives, and lesson sequence.

The administrator can:

1. Review the teacher’s proposal.
2. Request revisions.
3. Approve a successful proposal as a reusable curriculum.
4. Publish the curriculum for future courses or students.

The database separates curriculum proposals, approved curricula, and delivered course instances.

## 4. AI Direction

AI is limited in the MVP to draft transcription of student speaking homework.

The teacher remains responsible for reviewing and correcting the transcript and giving the final feedback. AI pronunciation scoring, automated writing evaluation, automated IELTS band scoring, and AI conversation practice are future features.

## 5. Selected Technology

The project will use a Full Rust implementation:

- Rust for backend and frontend application code.
- Axum for the backend HTTP API.
- Leptos for the WebAssembly web interface.
- PostgreSQL for relational data.
- SQLx for PostgreSQL access and embedded migrations.
- Argon2 for password hashing.
- JWT bearer tokens for authentication.
- Docker Compose through OrbStack for local PostgreSQL development.
- OpenAI API for future speaking-homework transcription.

The MVP remains web-first. The exact deployment platform and production authentication secret management will be decided later.

## 6. Repository Structure

```text
EnglishTeachingPlatform/
├── backend/                 # Axum backend service
│   ├── migrations/          # SQLx database migrations
│   └── src/main.rs          # Current API implementation
├── frontend/                # Leptos WebAssembly frontend shell
├── Cargo.toml               # Rust workspace configuration
├── Cargo.lock               # Locked Rust dependencies
├── docker-compose.yml       # PostgreSQL development service
├── .env.example             # Development environment template
├── BRD.md                   # Business Requirements Document
├── requirement.md           # Machine and development requirements
├── README.md                # Setup and usage guide
└── PROJECT_STATUS.md        # This project memory/status document
```

## 7. Implemented So Far

### 7.1 Project foundation

- Created a Rust workspace containing `backend` and `frontend` packages.
- Added a basic Leptos frontend shell.
- Added an Axum backend service.
- Added formatting and workspace lint configuration.
- Added environment and Git ignore templates.

### 7.2 Local development database

- Added `docker-compose.yml` using `postgres:18-alpine`.
- Configured the named volume at `/var/lib/postgresql`, which is required by PostgreSQL 18 images.
- Verified the PostgreSQL container runs healthy through OrbStack.
- Database development connection:

```text
postgres://english_platform:english_platform_dev@localhost:5432/english_platform
```

### 7.3 SQLx integration

- Added SQLx PostgreSQL support to the backend.
- Backend connects to PostgreSQL during startup.
- Embedded SQLx migrations run automatically during startup.
- The health endpoint checks the database with `SELECT 1`.

### 7.4 Database migrations

`0001_initial.sql` created:

- `app_users`

`0002_core_learning.sql` created:

- `teacher_profiles`
- `student_profiles`
- `curriculum_proposals`
- `curricula`
- `courses`
- `lessons`
- `enrollments`

`0003_authentication.sql` created:

- `app_users.password_hash`
- `app_users.is_active`
- `app_users.last_login_at`

### 7.5 Authentication and role-based access

- Public student registration at `POST /api/auth/register`.
- Login at `POST /api/auth/login`.
- Current authenticated user at `GET /api/auth/me`.
- Argon2 password hashing.
- JWT tokens valid for 24 hours.
- Active-account validation on every authenticated request.
- Role checks for student, teacher, and admin routes.
- Public registration cannot self-select teacher or admin roles.

Current protected routes:

```text
GET /api/student/dashboard
GET /api/teacher/dashboard
GET /api/admin/dashboard
```

### 7.6 Teacher course management

- Added `GET /api/teacher/courses` for listing the authenticated teacher’s courses.
- Added `POST /api/teacher/courses` for creating draft courses.
- Both endpoints require a valid bearer token with the `teacher` role.
- Course creation validates the title, duration, and IELTS target band.
- Added a Leptos teacher course-management screen with:
  - Teacher token access panel for the current development phase.
  - Course title, description, IELTS target band, and duration fields.
  - Course creation with loading, success, and error states.
  - Course library loading and draft-course display.
  - Responsive styling for desktop and mobile layouts.

The temporary token input will be replaced by the web login flow in a later step.

## 8. Verification Completed

The following checks have passed:

- Rust compiler and Cargo installation.
- WebAssembly target installation.
- `cargo-leptos` installation.
- Docker and Docker Compose availability.
- PostgreSQL container health.
- Backend compilation.
- Frontend compilation for `wasm32-unknown-unknown`.
- Rust formatting check.
- Database migration application.
- Database-backed health endpoint.
- Student registration.
- Student login.
- Authenticated current-user request.
- Student authorization returning `200`.
- Student attempting teacher route returning `403`.
- Unauthenticated protected request returning `401`.
- Teacher course creation and listing.
- Student access to the teacher course endpoint returning `403`.

Health endpoint:

```text
http://localhost:3000/api/health
```

Expected response:

```json
{"status":"ok","service":"english-platform-backend","database":"ok"}
```

## 9. Development Commands

Start PostgreSQL:

```bash
docker compose up -d postgres
```

Run the backend:

```bash
cargo run -p english-platform-backend
```

Check the backend:

```bash
cargo check -p english-platform-backend
```

Check the frontend:

```bash
cargo check -p english-platform-frontend --target wasm32-unknown-unknown
```

Format the workspace:

```bash
cargo fmt --all
```

## 10. Current Git Context

The last committed implementation before the authentication work was:

```text
e2d7667 Implement initial Rust database integration
```

The authentication implementation and this status document are currently uncommitted changes. They should be reviewed, committed, and pushed when the user requests it.

## 11. Next Recommended Work

The next product implementation should build on this foundation:

1. Add proper account-management and teacher/admin provisioning workflows.
2. Add frontend authentication screens.
3. Add course editing, archiving, and curriculum proposal workflows.
4. Build student course and lesson screens.
5. Add assignments, submissions, and teacher feedback.
6. Add IELTS exams and mock exams.
7. Add calendar events and Google Meet links.
8. Add speaking-audio uploads and AI transcription.
