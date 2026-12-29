# Development Requirements

## English Teaching Platform

**Technology direction:** Rust application with optional speech tools<br>
**Target environment:** macOS Apple Silicon (`arm64`)  
**Document status:** Initial setup checklist  
**Date:** 19 December 2026

## 1. Current Machine Check

The development machine was checked from the project directory.

| Tool | Status | Detected version or note |
|---|---|---|
| Git | Installed | `2.50.1` |
| Homebrew | Installed | `5.1.14` |
| PostgreSQL client | Installed | `psql 18.4` |
| PostgreSQL server | Not currently responding | `localhost:5432` returned no response |
| Docker | Installed | `29.4.0` |
| Docker Compose | Installed | `v5.1.2` |
| Rust compiler | Not installed | Install Rust toolchain |
| Cargo | Not installed | Installed with Rust |
| rustup | Not installed | Recommended Rust installer |
| WebAssembly target | Not installed | Add after Rust installation |
| Leptos tooling | Not installed | Install after Rust installation |
| Axum | Not installed | Added as a project dependency through `Cargo.toml` |
| SQLx CLI | Not installed | Optional but recommended for migrations |

## 2. Required Installation

### 2.1 Rust toolchain

Install Rust using the official `rustup` installer:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup default stable
```

Verify the installation:

```bash
rustc --version
cargo --version
rustup --version
```

The project should use the stable Rust channel unless a later technical decision requires a specific toolchain version.

### 2.2 WebAssembly target

The Rust web frontend will compile to WebAssembly. Install the browser target:

```bash
rustup target add wasm32-unknown-unknown
```

### 2.3 Leptos development tooling

Leptos is the proposed Rust framework for the web interface. Install the project tooling after Rust is available:

```bash
cargo install cargo-leptos
```

The final project setup should confirm the compatible Leptos version and whether `cargo-leptos` or another build tool is used.

### 2.4 PostgreSQL database

PostgreSQL is required for application data, including users, courses, curricula, lessons, assignments, exams, mock exams, calendar events, submissions, and progress records.

Docker is already installed, so the preferred development approach is to run PostgreSQL in a project-managed container. This avoids requiring a separate local database service and makes setup more reproducible.

The PostgreSQL client is already available through `psql`.

The database server is not currently responding on `localhost:5432`, so a local database must either be started or a project Docker Compose service must be created.

### 2.5 SQLx CLI

SQLx is the recommended database access and migration approach for the Rust backend. Install its command-line tool with PostgreSQL support:

```bash
cargo install sqlx-cli --no-default-features --features rustls,postgres
```

The application will use SQLx migrations committed to the repository rather than manually applied database changes.

## 3. Project-Level Rust Dependencies

These are application dependencies and should be declared in `Cargo.toml`; they do not need to be installed globally:

- `leptos` for the Rust web interface.
- `axum` for backend HTTP APIs.
- `tokio` for asynchronous runtime support.
- `sqlx` for PostgreSQL access and migrations.
- `serde` and `serde_json` for serialization.
- `uuid` for identifiers.
- `chrono` or `time` for dates and calendar events.
- `validator` or equivalent for request validation.
- `tracing` and `tracing-subscriber` for application logging.
- `thiserror` and/or `anyhow` for error handling.
- An HTTP client such as `reqwest` for external integrations.
- A Rust-compatible authentication and session solution.
- A Rust-compatible multipart upload solution for documents and speaking audio.

Exact versions should be selected during project scaffolding and locked in `Cargo.lock`.

## 4. External Services and Configuration

The MVP may require the following external configuration:

### Required during implementation

- PostgreSQL connection string.
- Application secret for session or token signing.
- Development and production environment files.

### Required when AI transcription is implemented

- OpenAI API key.
- Audio upload and retention policy.
- Maximum audio file size and supported audio formats.
- Teacher review workflow for correcting draft transcripts.

### Optional for the MVP

- Google Meet links stored as calendar-event URLs.
- Email delivery provider for reminders and notifications.
- Cloud object storage if local or Docker-based file storage is not sufficient.

API keys and secrets must not be committed to Git. Use environment variables or a secret manager.

## 5. Recommended Development Commands After Installation

```bash
rustc --version
cargo --version
rustup target list --installed
cargo leptos --version
sqlx --version
psql --version
docker --version
docker compose version
```

## 6. Not Required for the First Phase

The following do not need to be installed for the initial MVP:

- React or Next.js.
- A mobile development SDK.
- Video-conferencing infrastructure.
- Payment-provider SDKs.
- AI pronunciation-scoring tools.

## 7. Browser development server

Install Node.js 20+ with npm for the [Praat asset build](frontend/stage-praat.mjs). The current CSR frontend uses Trunk:

    cargo install trunk
    cd frontend
    trunk serve --open

## 8. Setup Order

1. Install `rustup` and the stable Rust toolchain.
2. Add the `wasm32-unknown-unknown` target.
3. Install `cargo-leptos`.
4. Install the SQLx CLI.
5. Start PostgreSQL through Docker Compose or configure a local PostgreSQL server.
6. Scaffold the Rust workspace.
7. Add application dependencies to `Cargo.toml`.
8. Create the first database migration.
9. Build the initial health-check endpoint and web shell.
