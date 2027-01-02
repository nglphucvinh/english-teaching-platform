# Project Status and Working Memory

## English Teaching Platform

**Last updated:** 2 January 2027<br>
**Workflow reference:** [Platform flowcharts](docs/flows/README.md)<br>
**Progress tracker:** [Implementation checklist](checklist.md)<br>
**Agreed roadmap:** [Release priorities](BRD.md#next-release-priorities) · [Steps 19–29](checklist.md#ielts-learning-roadmap)<br>
**Technology direction:** Rust application with optional speech tools<br>
**Current phase:** [Step 23](checklist.md#step-23--ielts-simulator-and-practice) is in progress. Render staging includes Reading and Writing practice, the [Speaking Transcriber](README.md#speaking-transcriber) and [Teacher Tools with background checks and notifications](deploy/render.md#staging-results-for-prs-88-to-92). [Steps 23B.1d.5a and 23B.1d.5b are deployed and migration 0041 is verified](deploy/render.md#staging-results-for-pr-96). [Steps 23B.1d.6a–6d are deployed in PR #98](deploy/render.md#staging-results-for-pr-98). Test [transcript updates](deploy/render.md#verify-transcript-updates), [feedback style](deploy/render.md#verify-feedback-style), [overall feedback](deploy/render.md#verify-overall-feedback), [word review](deploy/render.md#verify-pronunciation-word-review) and Praat fallback, then [test speaking notifications](deploy/render.md#verify-speaking-notifications-on-staging) before Step 23B.1e tutor validation and Listening. [Pause Lab](https://nglphucvinh-ielts-pause-lab.static.hf.space/) remains a separate public demo. Physical mobile and Step 18 launch checks remain open. Production remains disabled.

**[Steps 23B.1d.9a–9e · Automatic Part 1 review](docs/speaking-transcriber.md#automatic-part-1-review)** · [PR #107 is live on Render staging and Neon migrations 0045 and 0046 are verified](deploy/render.md#staging-results-for-pr-107). The signed-in upload form showed automatic selection. [Live processing and physical phone checks](deploy/render.md#verify-automatic-part-1-review) remain open.

**[Guided pronunciation review](docs/azure-pronunciation.md#compare-azure-and-whisper)** · [PR #103 deployed Steps 23B.1d.8a and 8b](deploy/render.md#staging-results-for-pr-103). [PR #105 deployed Step 23B.1d.8c on Render staging](deploy/render.md#staging-results-for-pr-105). Staging Neon is verified through migration 0044. The [signed-in sound review walkthrough](deploy/render.md#verify-pronunciation-sound-details) remains open.

**[Private speaking folders](docs/speaking-transcriber.md#organize-private-reviews)** · [Steps 23B.1d.7a–7d are deployed on Render staging in PR #100](deploy/render.md#staging-results-for-pr-100). Public health and frontend checks passed. The [signed-in folder walkthrough](deploy/render.md#verify-private-review-folders) remains open.

**Teacher Tools** · The owner checked [Speaking Assessment on Render staging](deploy/render.md#staging-results-for-pr-86). Keep Parts 1–3 private to the teacher. Writing Assessment stays **Coming soon**.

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

The first release is free and web-only, including mobile browsers. Focus on reliable practice between lessons and a manageable marking workload for the tutor.

### Roadmap decisions

On 23 December 2026 the owner agreed to an IELTS-first roadmap for one independent tutor and adult students. [BRD §14](BRD.md#14-ielts-learning-roadmap) records the priorities and feature IDs. [Steps 19–29](checklist.md#ielts-learning-roadmap) track acceptance. Step 18 remains active and production remains disabled.

| Steps | What to build on | Next outcome |
| --- | --- | --- |
| 19 | [Private drafts](README.md#autosave-and-recovery) and fixed deadlines with extra time are live on staging. [Both roles recovered saved work](#step-19-staging-verification). | The owner confirmed completion after PR #46. |
| 20 | [Personalized home pages and grading](README.md#personalized-dashboards-and-centralized-grading) use existing course permissions, audio, drafts and correction history. | Deployed to Render. Neon confirmed migration 0023. |
| 21 | [IELTS rubrics and feedback](README.md#ielts-rubrics-and-feedback) are live on staging. | Neon confirmed migration 0024. |
| 22 | The [teaching library](README.md#teaching-resources) combines versioned questions, materials and existing curricula. | Deployed to Render. Neon confirmed migration 0025. |
| 23 | [Reading and Writing](README.md#ielts-simulator-and-practice), [course reviews](README.md#speaking-transcriber) and [private speaking assessments](#teacher-tools) are on staging. See [background speaking reviews](#background-speaking-reviews-and-notifications). | Verify [word review](deploy/render.md#verify-pronunciation-word-review) and Praat fallback, then validate with the tutor before Listening. Preserve the [remaining Step 23 work](#remaining-step-23-work). |
| 24–25 | Profiles store goals and bands. Progress reports include missed questions and private vocabulary notes. | Use diagnostic evidence, study time and an optional exam date for weekly plans. Turn released errors and vocabulary into scheduled revision. |
| 26–27 | Class reports and in-app notifications already exist. | Add skill trends, exports, portfolios, private tutor notes, lesson planning, safe copying, bulk actions and configurable reminders. |
| 28 | F26 transcription and the Speaking portion of F27 shipped in [Steps 23A and 23B](#step-23b-provider-switch). | Add other drafting, spending controls and practice assistance under the [AI limits](BRD.md#ai-scope). |
| 29 | The current scope is free IELTS preparation. | Decide separately whether additional exams or commercial features justify investment. No implementation commitment. |

**Design decisions to preserve**

- Keep the navy and gold design. Prioritize a clear next action on each home page. Group student revision under **Practice** and teacher materials under **Teaching resources**. Keep detailed analytics in reports.
- Reuse role checks, course ownership, enrollment and version history. Course copies exclude student records. Keep private tutor notes, question keys and draft feedback out of learner views and exports.
- Assess progress against the learner's own baseline. Label bands as practice estimates. Use original, teacher-created or licensed material. Track recovery, feedback turnaround, plan completion and recurring errors before setting improvement targets.
- Keep Google Meet links. Defer native apps, parent access, marketplaces, corporate portals and built-in video. Exclude public rankings, social feeds, virtual currencies, intrusive proctoring and misleading certificates. See [scope boundaries](BRD.md#9-out-of-scope-for-the-initial-mvp).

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

Step 11 merged in [PR #23](https://github.com/nglphucvinh/english-teaching-platform/pull/23) on 20 December 2026 (`88cf940`). The [curriculum workflow](README.md#curriculum-proposals) uses versioned reviews and stores a snapshot at approval. Publication is a separate administrator action. Teachers can copy a published plan into an independent draft course with ordered draft lessons. Revision history stays in `curriculum_reviews`. Publishing a curriculum does not enroll students or publish lessons.

## 4. AI Direction

The owner prefers Groq with the option to select OpenAI. [Step 23B](#step-23b-provider-switch) keeps permission specific to the provider and purpose. Groq previews use the transcript and questions. The follow-up Groq request uses Azure measurements and selected words for pronunciation and fluency suggestions. Teachers listen for pace and pronunciation, edit the draft and decide which comments, transcript and teacher-entered scores to return. The active Render provider still needs verification in the teacher workspace.

The teacher approves transcripts, feedback and final Writing and Speaking grades. Step 24 starts with explainable recommendations that work without AI. Step 28 covers optional feedback and question drafts plus practice-only language support. Require appropriate consent, usage limits and cost controls. Disable writing assistance in timed simulations and formal assessments.

Conversation practice remains deferred. Step 23B.1 evaluates acoustic evidence for teacher review. Step 23C covers private validation of automated pronunciation scores and AI band estimates. Any release requires independent validation and a separate decision. Exclude automated final grading of essays and speaking. Existing objective answer scoring stays in place.

## 5. Selected Technology

The application uses Rust for the API and web interface. Step 23B.1c adds isolated speech tools.

- Rust for backend and frontend application code.
- Axum for the backend HTTP API.
- Leptos for the WebAssembly web interface.
- PostgreSQL for relational data.
- SQLx for PostgreSQL access and embedded migrations.
- Argon2 for password hashing.
- JWT bearer tokens for authentication.
- Docker Compose through OrbStack for local PostgreSQL development.
- Optional Groq or OpenAI API for speaking transcription and private feedback previews.
- Optional Python Speech SDK child process and FFmpeg for Azure pronunciation checks. The browser pause worker uses JavaScript bindings to Praat WebAssembly. Node.js and npm stage these assets during the Trunk build.

The MVP remains web-first. Keep application secrets in the API service environment and out of Git and frontend builds.

### Production hosting

The [Step 18 setup guide](deploy/render.md) covers the current hosting setup. Use a Render Static Site for the Trunk build, a Render Web Service in Singapore for Axum, Neon PostgreSQL 18 in AWS Singapore and private Cloudflare R2 Standard for files. The [staging project](https://console.neon.tech/) is linked on its default branch named `production`. The [staging API](https://etp-api-staging.onrender.com/api/health) runs in Singapore on Render Free with manual deploys. The [Leptos frontend](https://etp-web-staging.onrender.com) remains on Render. See the [deployment record](deploy/render.md#staging-results-for-pr-49) for staging checks.

The project uses Cloudflare for `ourenglishdesk.fyi` and [Resend in Tokyo](deploy/render.md#teacher-invitation-email) for outbound mail from `mail.ourenglishdesk.fyi`. The production web hostname and hosting budget are still open.

The initial [Render deployment](https://dashboard.render.com/) of `360342f` passed HTTPS and database health checks. Anonymous requests to the current-user, admin user list and material endpoints returned 401. The deployed worker consumed an isolated Neon cleanup job and removed its synthetic R2 object. The API is public and student registration is open. Use test data only.

Verified pooled and direct Neon connections with read-only queries, including a direct SQLx TLS check. All 19 migrations through 0020 and a synthetic admin bootstrap passed on an isolated local PostgreSQL 18 instance. The first 19 migration checksums matched on staging. On 31 December 2026 [Neon staging verification](deploy/render.md#staging-results-for-pr-80) confirmed all 34 SQLx migrations through 0035 succeeded and matched the repository checksums. Verified one active administrator and its bootstrap audit entry. Administrator sign-in, session reload and sign-out passed in Chrome. Local development and CI continue to use PostgreSQL 19.

The staging administrator now uses a separate address from the Neon sign-in. The change was audited and previous sessions were revoked. [Preview Teacher and Preview Student](deploy/render.md#test-as-a-teacher-and-student) are synthetic staging accounts retained for manual testing. Same-origin login, profile and role-specific course list requests passed for both. The teacher already had a password, so this check did not exercise email setup. Keep credentials and invitation links out of project files.

The [static site](https://dashboard.render.com/) uses `PLATFORM_SAME_ORIGIN=1` with a Render rewrite from `/api/*` to the staging backend. Chrome loaded the sign-in form. A temporary student registered, signed in and retrieved the matching profile through the rewrite. A subsequent anonymous request returned 401. The temporary student was removed. The initial proxy served `max-age=0`. With the Axum response header in place, both origins returned `Cache-Control: private, no-store` on authenticated and anonymous profile checks. All 67 API requests in the staging workflow passed the header check. [CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/50984186965) passed for the fix. Keep staging limited to synthetic data.

Chrome verified a teacher PDF, 9 MiB and 101 MiB homework submissions and private playback of a recording from a virtual microphone. The 101 MiB upload took about 7 minutes 45 seconds. [Staging results](deploy/render.md#5-validate-staging-and-control-costs) include retry behavior, download hashes, access revocation and retained synthetic files. The [idle usage checks](deploy/render.md#check-idle-usage) cover deadline-based cleanup, browser polling and database suspension. Measure Neon compute and Render bandwidth before choosing production plans.

The dual-architecture [Linux deployment](deploy/README.md) and its Compose recovery scripts remain a fallback. The GitHub SSH job does not deploy to Render.

### Production lesson storage

Cloudflare R2 Standard was selected on 20 December 2026. Keep original files in a private bucket, lesson metadata and permissions in PostgreSQL, and the local filesystem for development. The production bucket has yet to be provisioned. Use the [Step 18 checklist](checklist.md#step-18--production-deployment) for rollout.

The Rust storage client verified a presigned single-part multipart upload to `etp-staging-files`, completion with the returned ETag, an exact 54-byte authenticated readback and deletion followed by a missing-object check. An unsigned S3 GET returned HTTP 400. Cloudflare confirmed disabled public access and a one-day incomplete multipart abort rule. The [staging CORS rule](deploy/r2-cors-staging.json) passed a signed upload check with the site origin, exposed ETag and rejected an unrelated origin. Chrome uploaded a small PDF directly to R2 without the platform bearer token. The enrolled student downloaded identical bytes. A 200 MiB deck also passed after simulated interruptions, a manual restart and an automatic retry. Both the API and Chrome rejected 200 MiB plus one byte. Verify token scope and test course quotas. The web service loads its [R2 credentials](deploy/render.md#3-deploy-the-api) from a Render secret file.

Configure `MATERIALS_BUCKET`, `AWS_REGION=auto` and `AWS_ENDPOINT=https://<ACCOUNT_ID>.r2.cloudflarestorage.com` with bucket-scoped credentials in backend secrets. Leave `MATERIALS_DIR` unset. Monitor storage and request usage against [R2 Standard pricing](https://developers.cloudflare.com/r2/pricing/). The free allowance is shared across courses.

Step 10 streams uploads through the API and uses multipart writes to the object store. Two sample decks exceed the [100 MB Cloudflare Free proxy limit](https://developers.cloudflare.com/support/troubleshooting/http-status-codes/4xx-client-error/error-413/). Step 18 adds direct lesson uploads using [presigned URLs](https://developers.cloudflare.com/r2/api/s3/presigned-urls/). The API authorizes and finalizes uploads, checks the completed file and retains per-download access checks.

## 6. Repository Structure

```text
EnglishTeachingPlatform/
├── backend/                 # Axum backend service
│   ├── migrations/          # SQLx database migrations
│   └── src/main.rs          # Current API implementation
├── feedback/                # Shared IELTS estimates and text anchors
├── frontend/                # Leptos WebAssembly frontend
│   ├── index.html           # Trunk browser entrypoint
│   ├── Trunk.toml           # Trunk build configuration
│   └── src/main.rs          # Login and teacher course UI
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

- Compose now specifies `postgres:19-alpine` after PR #16. The existing local development volume was initialized on PostgreSQL 18. Back up and migrate its data before changing major versions.
- Configured the named volume at `/var/lib/postgresql`, for PostgreSQL 18 and later.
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
- Startup refuses to run without a non-empty `JWT_SECRET` outside explicit `APP_ENV=development`; local development receives a random per-process secret instead of a shared fallback.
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
  - Authenticated session supplied by the frontend login flow.
  - Course title, description, IELTS target band, and duration fields.
  - Course creation with loading, success, and error states.
  - Course library loading and draft-course display.
  - Responsive styling for desktop and mobile layouts.

### 7.7 Frontend login and browser workflow

- Added a browser login screen calling the authentication API.
- Stores the JWT in browser local storage.
- Validates saved sessions on startup.
- Opens **Courses** for both roles. Teachers see **Course library** and students see **My courses**.
- Routes administrator accounts to the user directory and account editor.
- Added sign-out and invalid-session handling.
- Added Trunk configuration and the browser HTML entrypoint.
- Trunk was installed locally for development.

### 7.8 Student course and lesson workspace

- Added student-only `GET /api/student/courses` for active enrollments in active or completed courses.
- Added student-only `GET /api/student/courses/:course_id` for enrolled course details and published lessons.
- Student course queries exclude draft and archived courses and order enrollments safely with an aggregate timestamp.
- Added a responsive Leptos student workspace with course library, enrollment empty state, course detail, and published lesson objectives.
- Guarded asynchronous course selections against out-of-order responses and stale sessions.
- Prevented failed loads from displaying a previous course or incorrectly claiming the student has no enrollment.

Local development test accounts:

- Teacher: step4.teacher@example.com / password123
- Student: step3.student@example.com / password123

These accounts are for the local development database only.

### 7.9 Basic backend tests and local demo seed

- Added unit tests for role authorization, password verification, bearer-token parsing, and valid/invalid registration inputs.
- Extracted registration input checks into the private `valid_registration` helper so the existing validation behavior can be tested directly.
- Added `backend/seeds/0001_local_demo.sql` with teacher/student accounts, profiles, a sample course, lesson, and enrollment.
- The seed is restricted to the named local development databases, serializes seed runs, and leaves pre-existing reserved accounts untouched.
- Run it after migrations with:

```bash
psql -v ON_ERROR_STOP=1 "$DATABASE_URL" -f backend/seeds/0001_local_demo.sql
```

- The seed has a database-name guard; use only a local development database. The demo accounts use the documented local-only password `password123`.

### 7.10 Course validation and maintenance

- Course creation rejects invalid target bands and durations; target bands use half-band increments and the database enforces the same rule.
- Teacher course titles are unique per teacher at the database level.
- Dependency security updates and Renovate configuration are merged.

### 7.11 Account management and admin workspace ([PR #18](https://github.com/nglphucvinh/english-teaching-platform/pull/18))

- The one-time `bootstrap-admin` command creates the first administrator. See [setup instructions](README.md#administrator-setup-and-accounts).
- Administrators search, create, edit, activate and deactivate teacher and student accounts. Admin accounts are read-only. Changes invalidate previous sessions and are recorded in `account_audit`.
- Students register through the browser. Teachers and students can edit their own profiles. Migration 0007 also creates missing profiles for existing accounts.
- The backend uses the AWS-LC provider for JWT signing and verification. Database-backed tests exercise login, role restrictions, profile updates and session revocation.
- Migration 0008 adds version checks on profile edits and audits operator-only administrator password recovery. A stale profile save returns 409. Protected writes and login recheck the account inside their transactions.
- PR #18 merged on 20 December 2026 at `ce9c74d`. All 11 tests and both CI runs passed. All six Sourcery threads were resolved. Browser checks covered account creation, student signup, status changes and conflicting profile edits across two tabs.
- Follow the [deployment procedure](README.md#deploy-account-management) to drain old instances. Directory search indexing remains deferred in the checklist.

#### Teacher invitation emails ([PR #37](https://github.com/nglphucvinh/english-teaching-platform/pull/37))

The teacher onboarding change merged on 22 December 2026 UTC (`324c3db`). With [Resend configured on the backend](README.md#teacher-invitation-emails), administrators enter a name and email address. The teacher sets their own password through a single-use link that expires after 24 hours. Leaving the three email settings empty keeps manual password creation. Student signup and recovery for existing accounts are unchanged.

Migration 0021 stores the token hash and expiry on the pending teacher account. The API commits the account before requesting delivery. Administrators can retry from **Directory → Resend link**. Resending or editing the account invalidates the previous link. Setup consumes the token in the same database update that saves the password.

Local verification passed with 65 workspace tests, including concurrent link use, expiry, delivery failure and retry. The separate storage test was ignored. Browser checks used a mock API. The initial staging mailbox test used `onboarding@resend.dev`.

Resend verified the Cloudflare DNS records. Render redeployed the staging API with `EMAIL_FROM=noreply@mail.ourenglishdesk.fyi` and the [staging frontend](https://etp-web-staging.onrender.com) as `APP_PUBLIC_URL`. Direct and proxied health checks passed. The project owner confirmed that a teacher invitation from `noreply@mail.ourenglishdesk.fyi` reached a mailbox other than the Resend account email.

On 22 December 2026, a [separate staging test](deploy/render.md#teacher-invitation-email) verified resend and one-time password setup with a synthetic teacher. Both the superseded link and the used link failed on submission. Teacher sign-in worked before and after the reuse attempts. The test account was disabled.

### 7.12 Course lifecycle ([PR #19](https://github.com/nglphucvinh/english-teaching-platform/pull/19))

- Teachers edit draft and active courses, activate drafts and confirm archiving from the course library. Completed courses can be archived. Archived courses stay read-only in the teacher library and retain lessons and enrollment records.
- Migration 0009 adds course versions. The teacher API checks the owner, current session, course version and allowed transition before saving.
- The student library and detail API only expose active or completed courses with active enrollment. Browser checks covered a 16-month course, editing, invalid bands, conflicting changes and archive confirmation.
- PR #19 merged on 20 December 2026 at `15e815c`. All 17 tests and both CI runs passed. Both Sourcery threads were resolved. Course writes and student detail reads now return 503 on database timeouts.

### 7.13 Student enrollment ([PR #20](https://github.com/nglphucvinh/english-teaching-platform/pull/20))

- Teachers open **Students** on their own courses. Admins use **Student enrollment → Manage courses** to choose a course across teachers. Both use the [same roster API](README.md#student-enrollment).
- Enroll an active student by exact email on a draft or active course. A draft stays hidden until activation. Completed courses allow removals only and archived courses are read-only.
- Migration 0010 adds enrollment versions and an audit trail. Removal cancels the enrollment, immediately blocking further course and lesson requests. Re-enrollment restores the same row with a new version.
- Paused and completed enrollments are visible for removal but grant no access. Remove them before re-enrolling.
- All 21 tests passed on PostgreSQL 19. Browser checks covered invalid email lookup, teacher enrollment, student access, admin cancellation and confirmed removal, and the empty student library afterward.
- PR #20 merged on 20 December 2026 at `92fd186`. Both CI runs passed and the Sourcery finding about paused and completed enrollments was fixed and resolved.

### 7.14 Lessons and materials ([PR #21](https://github.com/nglphucvinh/english-teaching-platform/pull/21))

- Teachers manage draft lessons, instructions, objectives, order and attachments on their own draft and active courses. Returning a lesson to draft hides it before editing. Students see published lessons and can download the originals with active enrollment in active or completed courses.
- Migration 0011 adds lesson versions and attachment metadata. Files live in a private directory for local development or an S3-compatible bucket. Follow the [storage and deployment guide](README.md#private-lesson-storage). A private API route checks each download and keeps storage keys out of the browser.
- PPTX and PDF files are supported up to 200 MiB each. Browser checks with fresh accounts covered the milestone from admin setup and signup through a 16-month course, enrollment, draft editing, reordering, publication and student download. A separate local test verified 16 PowerPoint round trips. A local S3 emulator verified small and multipart transfers and removal with synthetic data.
- Migration 0012 adds idempotent creation and durable cleanup. Each course has a 2 GiB and 200-file budget. API downloads check access immediately and storage deletion is deferred.
- PR #21 merged on 20 December 2026 at `79a4267`. All 27 tests and both CI runs passed. All eight Sourcery findings were addressed.

### 7.15 Curriculum review and reuse ([PR #23](https://github.com/nglphucvinh/english-teaching-platform/pull/23))

Migration 0013 adds versioned reviews and approved snapshots. Submission retries reuse a teacher-scoped key. Legacy proposals require a valid plan before approval. All 31 tests, the browser workflow and GitHub CI passed. Sourcery's four findings were resolved.

### 7.16 Assignments and feedback

Step 12 merged in [PR #25](https://github.com/nglphucvinh/english-teaching-platform/pull/25) on 21 December 2026 (`3e10917`). Migration 0014 adds assignments, private files and attempt history. The [assignment workflow](README.md#assignments-and-feedback) supports a whole class or one student, deadlines, late attempts, optional scores and teacher-requested corrections. Assignment uploads share private storage and the course budget with lessons. Speaking transcription and outbound notifications remain in Steps 16 and 17.

All 37 tests and CI passed on `f502e8b`. The browser workflow covered private file downloads, lost upload and submission responses, corrections and feedback history. The three Sourcery findings were addressed. Sourcery skipped re-review after reaching its limit.

### 7.17 Shared calendar

Step 13 merged in [PR #27](https://github.com/nglphucvinh/english-teaching-platform/pull/27) on 21 December 2026 (`98eec41`). The [weekly calendar](README.md#shared-calendar) combines calendar occurrences from migration 0015 and read-only deadlines from Step 12. Teachers manage their own courses, administrators manage course schedules, and students see events through active enrollment. Google Meet links are restricted to individual lessons. Weekly series preserve local time and changes affect one occurrence. Reminders appear in the open calendar. Attendance and progress reporting remain in Step 15 and outbound notifications in Step 17.

All 41 tests and GitHub CI passed after integrating the Step 12 merge. Chrome checks covered weekly scheduling across daylight-saving changes, private Meet links, homework deadlines and individual occurrence changes. Sourcery skipped the final review after reaching its monthly limit.

### 7.18 Assessments and grading

Step 14 merged in [PR #28](https://github.com/nglphucvinh/english-teaching-platform/pull/28) on 21 December 2026 (`7ba5bf4`). It adds [assessment and grading workflows](README.md#assessments-and-grades) with migration 0016. Publication freezes the paper and opens a single attempt to each enrolled student. The server grades objective answers. Teachers grade rubric questions and can enter an indicative IELTS band. Speaking is assessed in person with text notes. Audio and transcription remain in Step 16. The calendar holds exam schedules separately.

All 45 tests and GitHub CI passed. Sourcery skipped the review after reaching its monthly limit. Chrome checks covered a mixed mock exam, mobile submission, switching between two students, rubric grading and private grade history.

### 7.19 Attendance and progress reports

Step 15 merged in [PR #29](https://github.com/nglphucvinh/english-teaching-platform/pull/29) on 21 December 2026 (`9bd0870`). It adds [attendance and progress reports](README.md#attendance-and-progress-reports) with migration 0017. Teachers and administrators record attendance by calendar occurrence against the current active roster. Late arrivals count as attended. Excused absences, cancellations and unmarked entries are excluded. Students track lesson completion and private vocabulary. Class and personal reports use the latest homework attempts and points from graded assessments.

All 51 tests and GitHub CI passed. Sourcery skipped the review after reaching its monthly limit. Chrome checks covered teacher attendance, administrator corrections, class reports, two students' separate progress and mobile layouts.

### 7.20 Speaking homework

Step 16 merged in [PR #30](https://github.com/nglphucvinh/english-teaching-platform/pull/30) on 21 December 2026 (`f694a0d`). It extends private assignments with [speaking homework](README.md#speaking-homework) and migration 0018. Students can record or upload audio. A teacher can request a draft from OpenAI only when the student opts in for that attempt. Teachers explicitly approve any text they return with feedback. Manual review works without a key. Before production, decide how long to retain submitted recordings and transcripts.

All 55 tests and GitHub CI passed. Sourcery skipped the review after reaching its monthly limit. Chrome checks used synthetic audio and a local transcription service to verify recording, private playback, corrections and opt-out submissions. Physical microphone and live OpenAI verification remain for deployment.

### 7.21 Messaging and notifications

Step 17 merged in [PR #32](https://github.com/nglphucvinh/english-teaching-platform/pull/32) on 21 December 2026 (`c4ed0b8`). Migration 0019 adds [course messaging and in-app notifications](README.md#messaging-and-notifications). Direct messages and assignment comments are private to a student and their course teacher. Announcements and published lesson discussions are shared with the class. Enrollment, course status, blocks and moderation determine what each participant can see. Administrators see reported posts only.

The inbox refreshes about once a minute outside **Inbox** or while viewing **Notifications**. Normal polling pauses after three minutes without interaction. While a private preview or pronunciation check is active, the teacher’s Inbox refreshes about every six seconds. Hidden tabs pause automatic requests. Open conversations refresh manually. No new provider credentials are required. Decide retention for messages and moderation records before production deployment in Step 18.

All 61 local tests passed, including six communication tests. GitHub CI passed. Sourcery skipped the review after reaching its monthly limit. Chrome checks covered the teacher, two students and the administrator on desktop and mobile layouts, including a private reply, class posts, reporting, blocking, unblocking and hiding a reported message.

### 7.22 Production deployment

The [deployment and recovery tools](deploy/README.md) merged in [PR #33](https://github.com/nglphucvinh/english-teaching-platform/pull/33) on 21 December 2026 UTC (`61b5c52`). The package runs Caddy, the API and PostgreSQL 19 under Compose. Only approved main releases can deploy over SSH after enabling the workflow. No production environment, credentials, host or bucket were provisioned.

Migration 0020 records pending direct lesson uploads. URL signing uses the existing S3 client. Development retains local storage. Local checks passed for 63 tests including a synthetic 101 MiB PPTX round trip through RustFS. Chrome verified that signed PUTs omitted the platform token. An isolated recovery drill restored a sample row and object. GitHub CI passed the packaged HTTPS check after switching the test to temporary loopback ports. Production still uses ports 80 and 443. Sourcery skipped the review after reaching its monthly limit. Repeat on staging R2 with approved files and verify HTTPS audio, retention policy, alerts and backups before launch.

### 7.23 Linux deployment support for ARM64 and x86-64

[PR #35](https://github.com/nglphucvinh/english-teaching-platform/pull/35) merged on 22 December 2026 UTC (`360342f`). [GitHub CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/50937511879) passed the shared Rust and frontend checks and both native Linux package and HTTPS tests. The workflow rejects incompatible binaries. Sourcery skipped the review after reaching its monthly limit. The repository variable `DEPLOY_ARCH` defaults to `arm64`. An x86-64 host requires `amd64`. The [deployment guide](deploy/README.md#check-the-cpu-before-enabling-deployments) covers verification and rollback. Hosting selection does not provision a VM or enable deployment.

### 7.24 Staging resource usage ([PR #40](https://github.com/nglphucvinh/english-teaching-platform/pull/40))

Keep staging on the free Render and Neon plans. Keep automatic deployments off and use the default TCP health check. The API checks its cleanup queue at startup, when local changes commit and when work comes due. A six-hour fallback covers missed signals. The inbox pauses automatic requests in hidden tabs and after three minutes without interaction. Reload pre-deployment tabs to apply the change.

On 22 December 2026, [CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51086004065) passed for `2a1d3d1`, including both Linux architectures. Local checks passed for 65 backend and three frontend tests plus a separate 101 MiB storage round trip. The cleanup test covered restart recovery locally. Staging still needs a restart drill.

The [staging measurements](deploy/render.md#staging-results-for-pr-40) showed a 51% reduction in the Brotli-compressed WebAssembly download. Neon reached `idle` and stayed idle after a liveness request. Total monthly savings remain unmeasured. Large homework uploads, audio and authorized downloads still use Render bandwidth.

### 7.25 IELTS Classroom workspaces ([PR #41](https://github.com/nglphucvinh/english-teaching-platform/pull/41))

The [teacher and student workspaces](README.md#teacher-and-student-workspaces) share a searchable course library, calendar, inbox and profile access. Teachers also see **Curricula**. The dashboard previews upcoming work and recent notifications. Course sections load on first visit. [Shared styles](frontend/src/base.css) define navy navigation (`#102c54`) and blue actions (`#1d4f99`). [Workspace styles](frontend/src/workspace.css) use gold for the selected navigation item and keyboard focus in the header.

Keep these behaviors when changing [navigation](frontend/src/workspace.rs) or [course editing](frontend/src/courses.rs).

- A title or description change refreshes the course header while keeping unfinished work in the course tools. Assignment creation fields live in browser memory. Only the [autosaved forms](README.md#autosave-and-recovery) can restore confirmed saves after reload or sign-out.
- The library applies successful saves even if the teacher has opened another course. Calendar updates preserve unfinished event and attendance forms by prompting for a manual refresh when needed.
- The app rechecks enrollment each time a student opens a course. Leaving **Assignments** stops an active speaking recording.

Manual review caught draft loss and delayed course updates. Sourcery skipped this PR after reaching its monthly allowance. All seven frontend tests passed locally. Chrome checks used simulated account data at six viewport widths from 320 to 1400 pixels. See the [staging results](deploy/render.md#staging-results-for-pr-41) for the separate live checks.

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
- Trunk frontend bundle build.
- Trunk server HTTP smoke test at http://127.0.0.1:8080 returning 200 OK.
- Process liveness at `GET /api/live` returns 204 without querying PostgreSQL. Database readiness at `GET /api/health` returns 200 when healthy and 503 if the database check fails.
- Student registration.
- Student login.
- Authenticated current-user request.
- Student authorization returning `200`.
- Student attempting teacher route returning `403`.
- Unauthenticated protected request returning `401`.
- Teacher course creation and listing.
- Student access to the teacher course endpoint returning `403`.
- Student course listing and enrolled-course access are available through `/api/student/courses` and `/api/student/courses/:course_id`.
- Production startup without `JWT_SECRET` fails closed; explicit development mode generates a random per-process secret.
- GitHub Actions CI passed on PR #1, including Clippy, tests, WASM checks, and the Trunk production build.
- Sourcery review findings on PR #1 were addressed and the review passed.
- `cargo fmt --all -- --check` and `cargo test -p english-platform-backend` passed after adding basic backend unit coverage (5 tests).
- CI, tests, WASM checks, and production Trunk builds are defined in GitHub Actions. Early merged PRs include backend test and local seed data (#2), dependency security and Renovate updates (#3–#9), CI branch auto-formatting (#10), and course target-band/duration validation (#11).

Health endpoint:

```text
http://localhost:3000/api/health
```

Expected response:

```json
{"status":"ok","service":"english-platform-backend","database":"ok"}
```

## 9. GitHub Actions CI

[PR #22](https://github.com/nglphucvinh/english-teaching-platform/pull/22) merged into `main` on 20 December 2026 (`cd66b9d`). A push to the open PR verified one full CI run and a separate lightweight formatting check.

The read-only [CI workflow](.github/workflows/ci.yml) runs on pull requests, pushes to `main` and manual dispatch. It checks the event commit, including the proposed merge on pull requests.

- Starts a PostgreSQL 19 test service.
- Checks Rust formatting with `cargo fmt --all -- --check`.
- Runs Clippy with warnings treated as errors.
- Runs `cargo test --workspace`.
- Checks the frontend for `wasm32-unknown-unknown`.
- Builds the frontend with `trunk build --release`.
- Uploads the built frontend as a workflow artifact.
- Caches Rust dependencies and cancels superseded runs for the same ref.

The [Rust auto-format workflow](.github/workflows/format.yml) runs on pushes to unprotected feature branches. A read-only job prepares a Rust-only patch. If formatting is needed, a separate job commits it as `chore: auto-format Rust` only while the branch still points to the triggering commit. A separate, retryable job dispatches CI for open PRs on the formatted branch. CI verifies that the proposed merge includes the dispatched head. Opening a PR later triggers normal PR checks. The formatter skips forks, protected branches, deleted branches and `main`.

Keep the VM job gated by `PRODUCTION_ENABLED` and the GitHub environment `production` disabled for Render. Render has its own deployment settings. Start with manual deploys of commits that passed CI.

## 10. Development Commands

Start PostgreSQL:

```bash
docker compose up -d postgres
```

Run the backend:

```bash
APP_ENV=development cargo run -p english-platform-backend
```

Check the backend:

```bash
cargo check -p english-platform-backend
```

Check the frontend:

```bash
cargo check -p english-platform-frontend --target wasm32-unknown-unknown
```

Run the frontend browser server:

```bash
cd frontend
trunk serve --open
```

Format the workspace:

```bash
cargo fmt --all
```

## 11. Current Git Context

[PR #96](https://github.com/nglphucvinh/english-teaching-platform/pull/96) merged into `main` at `77fb081` on 1 January 2027. [Main CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/53125865303). The owner confirmed the [Render staging deployment](deploy/render.md#staging-results-for-pr-96). A read-only check on the `production` branch of Neon project `etp-staging` matched all 40 SQLx versions and checksums through [0041](backend/migrations/0041_speaking_feedback_style.sql). Both health endpoints and the deployed frontend were checked. Production remains disabled.

[PR #94](https://github.com/nglphucvinh/english-teaching-platform/pull/94) merged into `main` at `dd4505d` on 1 January 2027. [CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/53069692485) and the owner confirmed the [Render staging deployment](deploy/render.md#staging-results-for-pr-94). A read-only Neon check matched all 39 SQLx migrations through [0040](backend/migrations/0040_overall_suggestion_budget.sql), including the outstanding 0036–0039 checksums. Both health endpoints reported a healthy database. Production remains disabled.

On 31 December 2026 the owner confirmed deployment of [PRs #88–#92 to Render staging](deploy/render.md#staging-results-for-prs-88-to-92). [PR #92](https://github.com/nglphucvinh/english-teaching-platform/pull/92) merged into `main` at `3dcda17`.

[PR #86](https://github.com/nglphucvinh/english-teaching-platform/pull/86) merged into `main` at `70f655a` on 31 December 2026. The owner deployed [Teacher Tools](#teacher-tools) to [Render staging](deploy/render.md#staging-results-for-pr-86) and checked the feature.

[PR #84](https://github.com/nglphucvinh/english-teaching-platform/pull/84) merged at `0c59f0c` on 31 December 2026. The owner deployed it to [Render staging](deploy/render.md#staging-results-for-pr-84) and confirmed that deleting a speaking review removed its database row and, after a delay, its R2 recording. No new migration was needed.

[PR #80](https://github.com/nglphucvinh/english-teaching-platform/pull/80) merged at `a73c621` on 31 December 2026. Both [Render staging services](deploy/render.md#staging-results-for-pr-80) went live on that commit with [feedback validation](#groq-feedback-validation) and [backend logging](#backend-logging-policy). The owner updated `RUST_LOG`. Startup logs confirmed `INFO` events outside the coaching module. Both health checks passed and Neon migration history matches the repository through 0035.

[PR #79](https://github.com/nglphucvinh/english-teaching-platform/pull/79) merged at `ded78b0` on 30 December 2026. [Staging logs](deploy/render.md#staging-results-for-pr-79) identified a rejected fluency comment on both attempts. A manual retry succeeded.

[PR #78](https://github.com/nglphucvinh/english-teaching-platform/pull/78) merged Step 23B.1d.3 at `18fdbd3` on 30 December 2026. [Main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/52704958727) passed. The owner reported deployment and Render confirmed both [staging services](deploy/render.md#staging-results-for-pr-78) live on that commit. The public frontend contains the [word review controls](#step-23b1d3-teacher-review-of-pronunciation-examples).

[PR #75](https://github.com/nglphucvinh/english-teaching-platform/pull/75) merged Step 23B.1d.2 into `main` at `7c0690e` on 29 December 2026. Both [Render staging services](deploy/render.md#staging-results-for-pr-75) ran that commit after deployment. The [main CI run](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/52545991986) passed Rust, frontend and Linux AMD64 and ARM64 package checks. Sourcery skipped the PR because its monthly allowance was exhausted.

[PR #74](https://github.com/nglphucvinh/english-teaching-platform/pull/74) merged Step 23B.1d.1 at `c0a91a4` on 29 December 2026. Render confirmed both API and frontend live on that commit. The frontend deployment finished at 14:29:47 UTC. Step 23B.1d.2 started from `c0a91a4` on `codex/step-23b-1d-2-speech-runtime`.

[PR #73](https://github.com/nglphucvinh/english-teaching-platform/pull/73) merged Step 23B.1d into `main` at `5ecf640` on 29 December 2026, following the initial Azure integration in [PR #72](https://github.com/nglphucvinh/english-teaching-platform/pull/72). The owner confirmed [deployment and transcriber access on Render staging](deploy/render.md#staging-results-for-pr-73).

[PR #59](https://github.com/nglphucvinh/english-teaching-platform/pull/59) merged Step 23B.1b into `main` at `3206b41` on 28 December 2026 UTC. The pilot files match `9cd9d72`. Intervening dependency updates changed `Cargo.lock` and `tools/pronunciation/requirements.txt`. The recorded local tests describe the original pilot environment. The [public Space](tools/pronunciation/PILOT.md#live-verification) was deployed separately at `a49c7e3`. No Render deployment is required by the pilot.

[PR #54](https://github.com/nglphucvinh/english-teaching-platform/pull/54) merged the Step 23B.1a benchmark into `main` at `34586af` on 27 December 2026 UTC. The tree matches the PR branch tip `ea03757`. This was an isolated research change with no Render deployment required. Step 23B.1b started from that merge on `codex/step-23b-1b-private-space`.

[PR #53](https://github.com/nglphucvinh/english-teaching-platform/pull/53) subsequently updated the backend `base64` dependency to 0.23 on `main` at `57e5d85`. Its deployment was not checked.

[PR #52](https://github.com/nglphucvinh/english-teaching-platform/pull/52) merged Step 23B into `main` at `2e4a969` on 26 December 2026 UTC. The merged tree matches `096fe12` including the Groq provider switch. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51957579345) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51959353315) passed. Sourcery skipped review because its monthly allowance was exhausted. The owner deployed to Render. [Staging checks](deploy/render.md#staging-results-for-pr-52) on 27 December verified both health endpoints, anonymous denial on the preview route, the updated frontend and migrations 0028 and 0029.

[PR #51](https://github.com/nglphucvinh/english-teaching-platform/pull/51) merged Step 23A into `main` at `2fcf79a` on 26 December 2026 UTC. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51925531539) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51926681968) passed. Sourcery skipped review because its monthly allowance was exhausted. The owner deployed to Render. [Read-only checks](deploy/render.md#staging-results-for-pr-51) confirmed both health endpoints, the Step 23A frontend at both entry points and migration 0027.

[PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50) merged the first part of Step 23 into `main` at `9c2f80f` on 26 December 2026 UTC. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51920476840) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51921476333) passed. Sourcery skipped review because its monthly allowance was exhausted. The owner reported deploying to Render. The [staging checks](deploy/render.md#staging-results-for-pr-50) confirmed API health and migration 0026. After the frontend redeploy, both public entry points served the Step 23 build with the expected controls.

[PR #49](https://github.com/nglphucvinh/english-teaching-platform/pull/49) merged Step 22 into `main` at `0c469d3` on 26 December 2026 UTC. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51890939419) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51892158125) passed. Sourcery skipped review because its monthly allowance was exhausted. The owner deployed to Render. [Staging checks](deploy/render.md#staging-results-for-pr-49) confirmed both health endpoints, the teaching library controls and migration 0025.

[PR #48](https://github.com/nglphucvinh/english-teaching-platform/pull/48) merged Step 21 into `main` at `60b3399` on 26 December 2026 UTC. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51886787952) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51887691743) passed. Sourcery skipped review because its monthly allowance was exhausted. The owner deployed to Render. [Staging checks](deploy/render.md#staging-results-for-pr-48) confirmed both health endpoints, the feedback controls and migration 0024.

[PR #47](https://github.com/nglphucvinh/english-teaching-platform/pull/47) merged Step 20 into `main` at `91b543b` on 26 December 2026 UTC. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51791274993) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51883895149) passed. Sourcery skipped the review because its monthly allowance was exhausted. The owner deployed to Render. [Staging checks](deploy/render.md#staging-results-for-pr-47) confirmed health, frontend controls and migration 0023.

[PR #46](https://github.com/nglphucvinh/english-teaching-platform/pull/46) merged the Step 19 staging record into `main` at `450b8a6`.

[PR #45](https://github.com/nglphucvinh/english-teaching-platform/pull/45) merged into `main` as `b88e3b2` on 23 December 2026 UTC. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51321847268) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51358511691) passed, including the 101 MiB storage check and both Linux architectures. Sourcery skipped review because its monthly allowance was exhausted. The changes were reviewed manually. Both Render services use manual deployment.

[PR #43](https://github.com/nglphucvinh/english-teaching-platform/pull/43) added the staging walkthrough at `7aa56e3` after the [PR #41 redesign](deploy/render.md#staging-results-for-pr-41). The [live walkthrough](deploy/render.md#staging-results-for-pr-45) passed on the Step 19 build.

## 12. Next Recommended Work

1. [Verify automatic Part 1 review](deploy/render.md#verify-automatic-part-1-review) with synthetic speech, including deferred timestamps and regeneration from saved evidence. [Test private folders on staging](deploy/render.md#verify-private-review-folders) on desktop and a physical phone with disposable reviews. [Test transcript corrections on staging](deploy/render.md#verify-transcript-updates) in both Groq editors. [Test feedback style](deploy/render.md#verify-feedback-style) and ask learners to explain and follow a practice goal during tutor evaluation. [Test overall feedback](deploy/render.md#verify-overall-feedback) with live Groq in Tools and a course. Record quality, latency and cost. Run the [staging word and sound review checks](deploy/render.md#verify-pronunciation-sound-details) with synthetic speech. On the next failed Groq validation, check [field-specific diagnostics](deploy/render.md#validation-reasons-after-migration-0035) and retry severity by reference. Check teacher edits and undo after [automatic feedback refinement](docs/azure-pronunciation.md#automatic-ielts-feedback-refinement) and exercise local Praat fallback on staging before Step 23B.1e tutor validation. Compare [pronunciation suggestions](docs/azure-pronunciation.md#detailed-assessment) with tutor judgments, tracking missed issues, false alarms, time saved and cost. Verify live three-minute processing, saved-clip usage, failure recovery and mobile playback on staging. Keep the [remaining simulator work](#remaining-step-23-work) open.
2. Repeat the [Speaking preview walkthrough](deploy/render.md#verify-speaking-previews-with-two-roles), [check background results and notifications](deploy/render.md#verify-speaking-notifications-on-staging) and repeat Reading and Writing checks on staging with synthetic data. Confirm the selected provider and validate output with the tutor before classroom use.
3. Continue [Step 18 staging validation](deploy/render.md#5-validate-staging-and-control-costs) with course quotas, slow uploads and overdue cleanup across an API restart. Record cold starts, memory and temporary disk use.
4. Test physical microphones and permission denial. Compare Render bandwidth and Neon compute over representative periods. Review MFA, R2 token scope and spending alerts.
5. Rehearse a coordinated Neon and R2 backup, restore and rollback before approving production.

### Step 19 local implementation

[Autosave and recovery](README.md#autosave-and-recovery) covers assessment answers, homework and corrections, and both teacher review forms. The server keeps the latest private copy for a provisional 30 days. Stale tabs retain local edits and offer to load the saved version. Submission and release consume the draft. No attachments or consent choices are restored. [Optional timing](README.md#timing-and-extra-time) freezes the learner’s allowance at start. Expiry closes formal assessments. The [Step 23 practice workflow](#step-23-local-implementation) automatically submits timed practice and mock sections at expiry.

The local Rust suite passed 69 backend and 7 frontend tests with the separate direct storage test ignored. PostgreSQL tests covered concurrent writers, permissions, retention, finality and expiry. Headless Chrome exercised interrupted student and teacher work, lost save responses, two tabs, cross-account isolation and keyboard playback with a synthetic WAV. Axe reported no violations on the tested roster, audio, homework, assessment and grading views at desktop and simulated mobile widths. The 200% root text check found no page overflow at 320, 375 and 1280 CSS pixels.

### Step 19 staging verification

On 25 December 2026, separate synthetic teacher and student accounts exercised the [live Render API and frontend](deploy/render.md#staging-results-for-pr-45). Reload and fresh sign-in restored homework, timed writing, teacher review and grading drafts. The stale homework tab blocked submission until the saved version was loaded. The 35-minute deadline stayed fixed. Drafts stayed private until submission or return, and a correction recovered separately from the original attempt.

Read-only Neon checks found two student drafts before submission, two teacher drafts during grading and zero drafts before archive. The archived course disappeared from the student library. Connection failure and retry tests remain local evidence.

After sign-out, the staging admin API confirmed `is_active=false` for both temporary accounts. The archived course history was retained and the preview accounts were untouched.

### Step 20 local implementation

The [home pages and grading queue](README.md#personalized-dashboards-and-centralized-grading) use the role-specific dashboard endpoints. Migration 0023 adds assignment skills and private saved comments. The teacher queue counts unreviewed attempts and assessments awaiting manual scoring across active courses. Overdue work and corrections awaiting resubmission appear separately.

The local suite passed 72 backend and 9 frontend tests. The separate direct-storage test remained ignored. PostgreSQL coverage includes cross-course counts, correction requests and resubmission, mixed skills, timed expiry, feedback ordering, private comments, role checks and teacher isolation.

Headless Chrome used two synthetic accounts and two courses. It exercised all four filters, empty results, private draft recovery after reload, saved comment reuse, grading across courses, a student correction, prior attempt history and WAV playback. Axe reported no violations and the browser measured no horizontal overflow on the two home pages, queue, review and audio views at 1280 and 320 CSS pixels. The narrow viewport was simulated.

### Step 21 local implementation

The [review guide](README.md#ielts-rubrics-and-feedback) covers F08 and F15. See the [Step 21 staging record](deploy/render.md#staging-results-for-pr-48) for deployment evidence.

- Teachers choose the assessed tasks per submission. Each selected rubric requires all four scores and explicit approval on return. A draft can be incomplete. Approval clears on score changes and reload.
- The shared Rust crate calculates [practice estimates](README.md#how-practice-estimates-work). Use unrounded means for the 1:2 Writing calculation and round estimates to the nearest half band with ties up. Course points and the optional teacher-entered overall band remain independent.
- Migration 0024 stores returned feedback on the exact attempt or submission. Private drafts use the existing version checks. The API validates the source ID, answer, quote and text range. Students can reuse the previous answer and compare the revision with the original. Each version retains its own comments.

Local PostgreSQL and Rust checks passed 75 backend, 9 frontend and 2 shared tests. The direct-storage test remained ignored. Coverage includes teacher isolation, private drafts, partial marks, missing approval, stale or overlapping selections, Unicode, weighting, speaking homework and correction history. Formatting, Clippy with warnings denied, the WebAssembly check and Trunk build passed.

Headless Chrome exercised teacher and student accounts against the local API. The teacher selected the second repeated word after an emoji, reused a saved comment, edited a score and recovered a private draft. Returning the correction kept the highlight on the original. A mixed paper showed Writing 7.0 and Speaking 6.5 separately from 9/15 course points. Axe reported no violations and the browser measured no horizontal overflow in the writing review, version comparison, mixed grading and result views at 1280 and 320 CSS pixels. The narrow viewport was simulated.

### Step 22 local implementation

The [library guide](README.md#teaching-resources) covers F05 and F14. See the [Step 22 staging record](deploy/render.md#staging-results-for-pr-49) for deployment evidence.

- Teachers open **Resources** for their private question bank, materials and existing curriculum workflow. Migration 0025 adds teacher-owned items, immutable versions and lesson attachments. Publishing a library version makes it available for reuse. The course teacher separately releases the lesson or paper.
- Assessments copy question content into the paper, including scoring rules. The student payload excludes keys, explanations and private marking notes. Teachers can still display a separate rubric to students.
- Draft lessons can reference a specific published resource version. A later library edit preserves that version. Source attribution travels with the material. Licence notes stay private. Text and stable HTTPS links cover the seven categories. External hosts control linked content. Private PDF and presentation uploads remain in the lesson workflow.

The locked workspace suite passed 79 backend, 9 frontend and 2 shared tests. The direct-storage test remained ignored locally. The four new PostgreSQL tests cover access, filtering, version history, stale edits, frozen grades, attribution, publication, attachment checks, link validation, retry safety and pagination. Formatting, Clippy with warnings denied, WebAssembly and Trunk builds passed.

In local Chrome, a synthetic teacher created, searched and revised a question, checked the prior answer, copied it into a quiz and published it. A synthetic student received 1/1 using the revised key and saw the passage attached to the published lesson. The quiz hid teacher notes. Axe found no violations and the browser measured no horizontal overflow on the question editor, bank results and student lesson at 1280 and 320 CSS pixels. The narrow viewport was simulated.

### Step 23 local implementation

[PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50) merged the first increment. The [practice guide](README.md#ielts-simulator-and-practice) and [flowchart](docs/flows/learning.md#11--practice-and-timed-mock-sections) cover the first part of F06 and F07. See the [staging checks](deploy/render.md#staging-results-for-pr-50) for deployment evidence.

- Teachers publish one skill per section using their current published bank versions. Publication freezes the questions, keys, passage and rules. The API removes bank explanations and marking notes from the copy. Teachers write student hints and explanations separately.
- Practice supports optional timing, hints, pauses, retries and review after each attempt. A timed mock runs continuously and reserves item marks and explanations for the final allowed attempt. Reading awards points. Writing supports self-review with a word count. Neither mode creates course grades.
- [Migration 0026](backend/migrations/0026_practice.sql) stores the learner’s versioned work, timer and attempt number together. The server fixes extra time at start, serializes writes per learner and section, and treats the last saved work as final at expiry even during downtime. Attempt history persists outside the temporary draft cleanup. Review retention before production.

**Local verification on 26 December 2026** All 95 active workspace tests passed (84 backend, nine frontend and two shared). The direct storage round trip was ignored. Formatting, Clippy with warnings denied, WebAssembly and Trunk builds passed. Five PostgreSQL integration tests exercise ownership, enrollment revocation, concurrent publication and starts, source revisions, stale saves, duplicate submission, timing, retries, release rules, supported formats and grade isolation.

In Chrome, a synthetic teacher published Reading practice and a timed Writing mock. A student recovered answers, notes, a highlight and a flag after pausing and reloading, scored 3/3 and began a blank retry. The Writing response and five-word count survived reload. Shortening the deadline in the temporary database exercised automatic submission and review. Axe reported no violations and the browser detected no horizontal overflow on the tested screens at 1280 and 320 CSS pixels. The narrow viewport was simulated.

### Remaining Step 23 work

[PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50) covers Reading and Writing practice and timed mock sections. These four items remain open under [F06 and F07](checklist.md#step-23--ielts-simulator-and-practice).

- [ ] **Listening** — Enforce playback limits by mode, permit replay in practice, support map and diagram tasks, and release transcripts only when allowed.
- [ ] **Speaking** — Cover all three parts, including timed cue card preparation, recording, microphone permission denial, playback, timestamped feedback and approved transcripts.
- [ ] **Formal assessment attempt limits** — Formal assessments currently allow one submission and close on expiry. Let teachers configure attempts and preserve earlier submissions and grades across retries, reconnects and duplicate requests.
- [ ] **Teacher-controlled result release** — Let teachers decide when students can see formal results, explanations and answers. Enforce release on the server and keep unreleased material out of practice, feedback and exports.

### Speaking transcriber request

On 26 December 2026 the teacher requested a way to upload student audio with a numbered IELTS exercise, see the transcript first, then receive feedback and an estimated Speaking band. The [approved sequence and fashion exercise example](docs/speaking-transcriber.md) record the request for evaluation. The owner approved [the phased roadmap](BRD.md#speaking-transcriber-sequence) and prioritized Step 23A before Listening.

Step 23A extends the Step 16 transcript workflow and Step 21 practice calculation to teacher-uploaded recordings. Keep exercise coverage separate from the four criteria. Short samples can receive feedback without an overall estimate.

Step 23B brings the Speaking portion of F27 forward for teacher-reviewed feedback drafts. Step 23C permits private F33 and F34 validation only. Require independent validation and an explicit release decision before learner-facing AI estimates. F35 automated final grading remains excluded.

### Step 23A local implementation

[Step 23A](checklist.md#step-23a--speaking-transcriber) shipped in [PR #51](deploy/render.md#staging-results-for-pr-51). The following checks describe the original build.

- [Migration 0027](backend/migrations/0027_speaking_reviews.sql) links one teacher recording to one active enrollment and a fixed exercise. Course access and enrollment are checked on playback, processing, saving and return. The review does not create homework or affect grades.
- A private review stays hidden until return. A permission request shares the audio and questions with the selected student. Only that student can opt in. The teacher explicitly requests generation. Permission withdrawal stops future requests and invalidates results still in flight. Manual transcription works with the provider disabled.
- The teacher can assign transcript selections to questions, set playback timestamps and save feedback with optional Speaking scores. Approval choices reset on reload. Returning a previewed review clears private drafts. [Workflow map](docs/flows/learning.md#12--reviewing-a-recording-from-class).
- The locked suite passed 99 active tests (87 backend, 10 frontend and two shared). The direct storage test was ignored locally. Formatting, Clippy with warnings denied, WebAssembly and Trunk passed. PostgreSQL tests covered opt-in, withdrawal during generation, retries, draft privacy, enrollment removal, independent release choices and grade isolation.
- Local Chrome checked the two-question fashion exercise with synthetic accounts and a test WAV. Manual review, permission changes, mapping a simulated transcript, autosave recovery, approval reset, preview and student playback passed. Axe found no violations or horizontal overflow in the tested upload, editor, preview and result screens at 1280 and simulated 320 CSS pixels. No real student audio or paid provider call was used.

The staging migration and frontend are verified. Test both roles on staging and settle recording and backup retention before production.

### Teacher Tools

- Use [Tools → Speaking Assessment](docs/speaking-transcriber.md#private-assessments-in-tools) for ad-hoc grading. Teachers choose Part 1, 2 or 3, upload audio and use the existing transcriber, pronunciation checks and optional teacher-entered bands. Keep **Writing Assessment** marked **Coming soon**. Existing student Writing practice stays available.
- [Migration 0036](backend/migrations/0036_teacher_tools.sql) binds each standalone review to its teacher’s private audio. No course or student is attached. Only the owner can play, edit or delete it from **Private review history**. No release, student notification, progress update or grade is created. Use the course transcriber for feedback a student should receive.
- Local verification passed 133 workspace tests and five Chrome walkthroughs using synthetic audio and simulated providers. The Tools walkthrough covered widths from 320 to 1280 CSS pixels. The [student Speaking simulator](#remaining-step-23-work) and live pronunciation checks remain separate.

### Background speaking reviews and notifications

- Both Tools and course reviews support [whole recordings and clips](docs/azure-pronunciation.md#teacher-workflow) of 1–180 seconds. Preserve fractional endpoints. The browser and decoder can disagree about the final milliseconds. Pad a shortfall of at most 50 ms with silence and reject larger gaps before spending Azure quota.
- Protect navigation until the API accepts the check. **You can leave now** means the API owns the work. [Migration 0037](backend/migrations/0037_pronunciation_jobs.sql) stores the latest job per review. After an API interruption, unfinished jobs expire after seven minutes from acceptance. Preserve saved evidence and never resend audio automatically on restart.
- Reopening a saved result uses no Azure quota. Let the teacher apply suggestions on return. Preserve edits and the existing [automatic refinement](docs/azure-pronunciation.md#automatic-ielts-feedback-refinement) of untouched Groq comments in the open editor.
- Keep [Groq and OpenAI private previews](docs/speaking-transcriber.md#private-preview-notifications) and [Azure assessments](docs/azure-pronunciation.md#assessment-notifications) as separate owner-only Inbox preferences, both enabled by default. Show status inline in the review or history. Elsewhere, show at most one popup across tabs per recent attempt. Dismissal leaves the item unread. Opening a failure never retries it.
- Keep the latest attempt per category and review in the Inbox for up to 30 days. Only the first ten minutes qualify for a popup. Do not expose private content or send alerts for earlier results on rollout. Returning feedback, deletion or loss of access removes visibility.

[PR #92](https://github.com/nglphucvinh/english-teaching-platform/pull/92) recorded 55 local checks with simulated providers and synthetic recordings. These covered 30 speaking review tests, 6 Inbox tests, 12 frontend tests and 7 Chrome scenarios. The [staging walkthrough](deploy/render.md#verify-speaking-notifications-on-staging) remains open.

### Speaking review deletion

- The active course teacher can [delete a course draft or returned review](docs/speaking-transcriber.md#deleting-a-review). If another tab saved edits or returned feedback, refresh the list and confirm again. Speaking homework and course grades are separate.
- A successful deletion revokes access immediately. The [cleanup worker](backend/src/materials.rs) waits at least five minutes for existing downloads, then deletes the audio and checks that it is gone. A visible R2 object during that window is expected. Check [the queue and retry deadline](deploy/render.md#staging-results-for-pr-84) before intervening.
- Local verification passed 130 workspace tests, the Chrome walkthrough at desktop and mobile widths and two disposable storage tests. A simulated storage failure left the job queued. The retry removed the selected object and preserved the other recording. Recovery across a Render restart remains open.

### Step 23B local implementation

On 26 December 2026 the owner requested OpenAI transcription and feedback by default immediately after **Save private preview**, with teacher corrections before sharing. [Workflow](README.md#speaking-transcriber) · [Decision and example](docs/speaking-transcriber.md) · [Open checks](checklist.md#step-23b--speaking-feedback).

- Based on `2fcf79a`. [Migration 0028](backend/migrations/0028_speaking_previews.sql) records the processing mode, status, attempts and authorization time. Existing reviews and transcription-only permissions retain their original scope.
- With a configured provider, private preview is the default. Storage and external processing require separate confirmations. Teachers can request permission in the app instead, or work manually without a key. Only the in-app request exposes the exercise and recording before return.
- In OpenAI mode, one [request](backend/src/speaking_preview.rs) uses the recording and exercise to draft transcripts and notes by question, four qualitative comments including pronunciation and an overall practice goal. The teacher can edit everything. Checking the draft is required for release. Sharing a transcript and approving a teacher-scored estimate remain separate. F33 and F34 scoring experiments stay private.
- The API starts work after save or student opt-in. Duplicate saves reuse the review. Three total attempts, two shared provider slots per replica and stale-job recovery limit repeat calls. Manual fallback and withdrawn permission invalidate pending results. There is no durable worker or account-wide spending cap.
- Local checks passed with 102 active tests (90 backend, 10 frontend and two shared). The direct storage test was ignored. Formatting, Clippy with warnings denied, WebAssembly and Trunk passed. Local Chrome with synthetic audio and a mock provider verified automatic generation, privacy, four comments, corrected transcript and pronunciation after reload, renewed review, teacher scoring and student playback. Axe and overflow checks passed on four screens at 1280 and simulated 320 CSS pixels.
- OpenAI responses were mocked locally. [Step 23B shipped with Groq support](#step-23b-provider-switch). See the [staging verification](deploy/render.md#staging-results-for-pr-52) and [remaining acceptance checks](checklist.md#step-23b--speaking-feedback).

### Step 23B provider switch

The owner subsequently requested Groq as the preferred provider, with the option to switch back to OpenAI. [PR #52](https://github.com/nglphucvinh/english-teaching-platform/pull/52) includes both providers and the provider-specific consent checks. [Configuration](README.md#transcriber-api-and-deployment) · [Render](deploy/render.md#optional-speaking-provider).

- Set `SPEAKING_PROVIDER=groq` and a fresh backend `GROQ_API_KEY` or select `openai` with `OPENAI_API_KEY`. [Migration 0029](backend/migrations/0029_speaking_provider.sql) keeps prior grants tied to OpenAI. Provider changes never reroute existing permissions for homework or reviews.
- Groq transcribes English using `whisper-large-v3-turbo`. Feedback uses `openai/gpt-oss-20b` hosted on Groq. It receives text only. Listen to evaluate pronunciation and pace. The original Whisper transcript stays private and can be reused after a failed feedback request.
- Two local live requests succeeded with a synthetic 7.9-second WAV and the two fashion questions. Whisper returned both sentences correctly apart from capitalization. The text model assigned both responses correctly and produced four feedback fields. No student audio or provider key was saved in the project. Test more varied recordings with the tutor before classroom use.
- The provider update passed 104 active workspace tests (92 backend, 10 frontend and two shared). One direct storage test was ignored locally. Formatting, Clippy, WebAssembly and Trunk passed. The two-role Chrome walkthrough used a loopback Groq mock. Private transcript display, editing, reloading and release passed. Axe found no violations or horizontal overflow in the four tested screens at 1280 and simulated 320 CSS pixels.
- The deployed bundle contains both provider names. The public checks did not verify Render secrets, the selected provider or end-to-end generation. Confirm the displayed name with a synthetic teacher account and check the manual workflow, draft privacy, release and student playback. Use a rotated key for live testing. No staging recording or external AI request was needed for deployment verification.

### Step 23B.1a local benchmark

On 27 December 2026 the owner approved the [pronunciation roadmap](BRD.md#speaking-transcriber-sequence) and prioritized a local comparison before Listening. Work started on `codex/step-23b-1a-pronunciation-benchmark` from `57e5d85` with the Step 23B deployment notes preserved.

- The [benchmark and recorded results](tools/pronunciation/README.md) use a separate Python environment. The Rust application and deployment remain unchanged. The local `tools/pronunciation/.local/` directory contains ignored weights, synthetic WAVs and a report. No student recordings, provider credentials, Hugging Face Space or paid inference were used.
- Ten controls across two macOS voices covered clean speech, a word substitution, silence, noise and a longer pause. Five tests passed. All 40 analysis outputs matched across two runs on identical files. Praat located both longer pauses. Whisper Phoneme CTC responded to the changed word with a supplied sound sequence, but several clean sounds also had negative margins. OpenPronounce missed both substitutions in reference mode and misrecognized “jeans” without a reference.
- Keep teacher playback and correction central. Evaluate pause markers first. Do not turn raw margins into error labels, learner scores or IELTS bands. The short synthetic comparison supplies no evidence of accuracy for spontaneous answers.
- PR #54 completed the synthetic comparison. Longer answers, accent variation, noise and mixed speakers remain part of the [tutor evaluation](checklist.md#step-23b1c--azure-pronunciation-assessment).

### Step 23B.1b public Static Space pilot

On 27 December 2026 the owner chose a free public [Hugging Face Static Space](https://huggingface.co/docs/hub/spaces-sdks-static) with Praat WebAssembly before Listening. Retain private Docker as a fallback. The branch name `codex/step-23b-1b-private-space` in [PR #59](https://github.com/nglphucvinh/english-teaching-platform/pull/59) reflects the earlier plan. [Pause Lab](tools/pronunciation/static/README.md) is separate from Render and teacher accounts.

- [Local results and publishing instructions](tools/pronunciation/PILOT.md) cover the generated tones, silence control, playback and Web Worker. The public demo contains no uploads, voice recordings, external inference or scoring. The original voice recordings remain local synthetic test inputs.
- Chrome 159 matched Python on all ten synthetic voice fixtures and all three portable controls. The measured long gap was 1.025–1.985 s. The clean static build matched the tested output. Browser tests covered playback state, mobile widths, local processing and recovery after a failed WebAssembly download. All 18 Python tests passed after the publishing updates.
- Published [Pause Lab](https://nglphucvinh-ielts-pause-lab.static.hf.space/) to the [public Static Space](https://huggingface.co/spaces/nglphucvinh/ielts-pause-lab) at [a49c7e3](https://huggingface.co/spaces/nglphucvinh/ielts-pause-lab/commit/a49c7e3921dd99695281019eb8a3dcf687f4bdd2) on 27 December 2026. The initial Hub build required credits. Build locally and publish the pinned assets with [the publisher](tools/pronunciation/PILOT.md#publish-the-static-space). No paid build, Docker deployment or Render changes.
- Signed-out Chrome verified the standalone app, Hugging Face embed and a 375 px viewport. All three controls and playback passed without further app HTTP requests when switching. The WASM file is 24.7 MB and desktop startup took about 21.5 s on one fresh run. [Physical mobile and memory checks](checklist.md#step-23b1b--public-static-space-pilot) remain open.
- The [private Docker fallback](tools/pronunciation/PILOT.md#docker-fallback) matched all ten cases locally on Linux AMD64. It uses application authentication and pinned synthetic inputs. Creating a new Docker Space [requires a paid plan](https://huggingface.co/docs/hub/spaces-overview). Never switch to remote analysis automatically.

### Step 23B.1c Azure Pronunciation Assessment

On 29 December 2026 the owner chose [Azure Pronunciation Assessment](docs/azure-pronunciation.md) before Listening. Preserve Groq for transcription and feedback and keep OpenAI selectable. Praat is the local pause fallback. The public Space and Docker pilot stay isolated from classroom data.

- The owner created a Free F0 Speech resource. A one-time [standalone SDK check](docs/azure-pronunciation.md#local-test-result) succeeded with synthetic speech. The prompt saved no key. The [integrated worker test](docs/azure-pronunciation.md#integrated-f0-test) passed on 29 December 2026 at 00:25 UTC. The portal confirmed Free in Southeast Asia. Both requests returned 200. The 34.713 s clip yielded seven utterances, 87 scored words and two replay cues, including recognition past 30 s. Azure Monitor’s 24-hour Audio Seconds Transcribed sum rose from 4 to 43 seconds, matching the 39 s reserved locally for both clips.
- [PR #72](https://github.com/nglphucvinh/english-teaching-platform/pull/72) merged. The deployed workflow uses the existing platform agreement for new teacher uploads and Azure checks. Omit repeat permission prompts. Keep the manual review option and leave older pending transcription requests and Speaking homework separate.
- Select **Load recording**, choose 1–180 seconds of learner speech and click **Check with Azure** to send only that interval. New checks leave the review private. Use unscripted en-US, prosody off, one request at a time and 15,000 seconds per UTC month by default. Step 23B.1d replaces the initial replay-only result.
- The PR #73 release includes migrations [0031](backend/migrations/0031_pronunciation_direct.sql) and [0032](backend/migrations/0032_pronunciation_results.sql). The [PR #80 staging check](deploy/render.md#staging-results-for-pr-80) confirmed these migrations and all subsequent versions through 0035.
- The [Render deployment rehearsal](deploy/render.md#optional-step-23b1c-pronunciation-checks) passed on Debian 12 AMD64 using Python 3.11.2, Speech SDK 1.53.2 and FFmpeg 5.1.9. Use the documented API commands and look for `Speech runtime OK` during build and startup before sending a test clip. The runtime checks use no credentials.

### Step 23B.1d Detailed pronunciation assessment and AI-assisted feedback

[Deployed to Render staging with PR #73](deploy/render.md#staging-results-for-pr-73). The owner confirmed the transcriber works. Teachers can use **Grading → Speaking transcriber → select a course → Open transcriber** or **Courses → select a course → Speaking**. The three-check cap is gone for pronunciation. Separate transcription and preview limits are unchanged.

- Show the [assessment summary](docs/azure-pronunciation.md#detailed-assessment) even if Azure flags no words. Display word and sound scores as listening prompts. The app’s below-75 threshold is provisional. There is no conversion to an IELTS band.
- Save bounded results per immutable recording and exact interval until feedback release. Opening a saved result uses no additional Azure quota. Preserve teacher-only access, active enrollment, monthly reservations and local Praat fallback.
- The initial Groq workflow used aggregate scores and up to five candidate words with sound evidence. No extra recording upload. Teachers can edit, dismiss or append the note to their existing Pronunciation comment. Only the normal teacher-reviewed report reaches the student.
- Local checks used simulated Azure and Groq responses, disposable PostgreSQL and Chrome. A fourth interval worked, and reopening an earlier result or retrying only a failed note consumed no extra Azure seconds.
- Verify live providers on synthetic speech and run Step 23B.1e tutor validation. Keep private scoring evaluation in Step 23C. Preserve all four [open simulator and assessment tasks](#remaining-step-23-work).

### Step 23B.1d.1 Automatic IELTS feedback refinement after pronunciation assessment

The owner approved this step before tutor validation because the PR #73 workflow left IELTS comments unchanged until the teacher appended a note. Development started on `codex/step-23b-1d-1-feedback-refinement` from `5ecf640`. See the [PR #74 deployment record](deploy/render.md#staging-results-for-pr-74).

- Use the existing Groq call and [migration 0033](backend/migrations/0033_pronunciation_fluency.sql) for separate pronunciation and pacing suggestions. Keep the initial coherence advice. Without a fluency measurement leave that criterion alone.
- The open teacher editor merges fresh results and successful feedback retries into untouched Groq comments through normal autosave. Protect individual teacher edits, including changes made during processing. Older edited previews without tracking and saved clips offer suggestions only. Manual reviews retain the existing practice note.
- Undo restores one previous comment per criterion and protects it from later automatic changes. Teacher review is required again before release. Keep history private, leave all bands unchanged and never automatically share results.
- Three local Chrome scenarios passed with synthetic audio and simulated Azure and Groq services. They covered manual reviews, untouched AI comments, typing while a check is pending, saved-clip reuse and undo after reload. The local release test confirmed that the returned report excludes the unused suggestion and undo history.
- After the PR #74 frontend deploy, the public WebAssembly bundle contained the new refinement message. The direct API and web proxy returned HTTP 200 with healthy database status. The startup timeout blocked new Azure checks until PR #75.
- On 30 December 2026 the owner confirmed that Groq [automatically updated IELTS Speaking feedback](docs/azure-pronunciation.md#automatic-ielts-feedback-refinement) after Azure pronunciation assessment on Render staging. Listening and the remaining Step 23 work stay open.

### Step 23B.1d.2 Speech runtime reliability

The owner approved this fix after the [PR #74 startup incident](deploy/render.md#staging-results-for-pr-74). The build passed, but the five-second FFmpeg version check timed out at startup. The API and database remained healthy with Azure disabled for that process. The cause of the delay is unknown.

- Allow each offline FFmpeg check 15 seconds and one retry on timeout. Limit the complete probe to 70 seconds plus two seconds for termination. Report missing or broken dependencies separately. Keep build failure strict and preserve Groq and the local Praat option on startup failure. Leave teacher requests, credentials, quotas and feedback logic unchanged.
- Local non-root Debian 12 AMD64 tests passed with the real SDK and FFmpeg. A stalled first version check recovered. Two decode timeouts, broken FFmpeg and missing Python each started the stub API with Azure disabled. Explicit disablement was preserved. Five offline worker tests passed. No provider calls or student recordings were used.
- [PR #75 staging verification](deploy/render.md#staging-results-for-pr-75) passed the offline build and startup checks on 29 December and a further startup on 30 December. Both health endpoints returned HTTP 200. The owner confirmed live Azure pronunciation works. The PR #74 incident is resolved.
- Keep the full three-minute test, per-criterion edits and undo, saved-clip usage, student release, local Praat fallback and mobile checks open.

### Step 23B.1d.3 Teacher review of pronunciation examples

[PR #78 on Render staging](deploy/render.md#staging-results-for-pr-78) addresses a recognition error where Azure heard “awesome” during a hesitation before “some”. The earlier **Hide** action only changed the current view. The worker saved 12 examples even when it counted 26.

- Keep every new candidate in playback order. Page through 12 at a time. **Exclude** and **Restore** affect one occurrence, so a genuine repetition can still inform coaching. Correct the transcript separately.
- Preserve automatic coaching by default. **Review words before sending examples to Groq** delays Groq coaching until the teacher requests it. Azure still checks the selected audio immediately. **Generate Groq feedback** or **Update Groq feedback** saves all pages together. Without Groq, use **Save word choices**. Keep teacher edits and the existing undo and release safeguards.
- PR #78 filtered exclusions before ranking up to five examples by explicit flag and then lower accuracy. Adjust the word count and mean accuracy for Groq. If an older result lacks an exact total, omit the adjusted accuracy after exclusions. Keep the original fluency measurement, summary cards and teacher-entered bands unchanged.
- [Migration 0034](backend/migrations/0034_pronunciation_review.sql) stores exclusions and a revision per private interval. Reopening, updating and retrying feedback use no Azure seconds. Rechecking a truncated older clip consumes Azure quota. On success it replaces the evidence and exclusions and waits for teacher review. Release deletes private assessments.
- The local workspace tests, six offline worker checks and three Chrome scenarios passed. Simulated providers covered all three pages of a 26-word review, exclusions, reload, teacher edits and a narrow viewport. Render passed the offline speech checks and both health checks. Keep the [live workflow and migration checks](checklist.md#step-23b1d3--teacher-review-of-pronunciation-examples), Praat fallback and physical mobile validation open.

### Groq pronunciation feedback reliability follow-up

The owner reported a failed first generation after excluding a word. A manual retry updated both comments without additional Azure use. The original failure had no diagnostic record, so its cause is unknown. The owner requested analysis of every included example and actionable failure logging.

- Send all included replay occurrences and ask Groq to identify supported patterns and cite two or three representative words when available. Preserve the original clip, per-occurrence exclusions and protection for teacher edits.
- Retry transient failures once and validate each criterion separately. Keep each valid suggestion on subsequent retries. Correlate the teacher message, browser console and [Render API diagnostics](deploy/render.md#diagnose-groq-pronunciation-feedback) with a random reference. Keep words, scores, recordings, student identifiers and raw provider output out of logs.
- [PR #79 deployed](deploy/render.md#staging-results-for-pr-79) without a migration. In a subsequent incident both attempts under one reference failed with `invalid_fluency`. A manual retry succeeded under a new reference. This confirms rejection of the generated fluency comment. PR #79 cannot identify which rule failed.

### Groq feedback validation

- The previous check rejected every digit and internal line break. Both could reject useful advice. Neither is a confirmed cause of the staging incident. Allow supported exercise quantities such as “3 times” and “30 seconds”, normalize ordinary whitespace and keep blocking scores, band references and unsupported numerals.
- Store fixed per-field reasons with the private assessment using [migration 0035](backend/migrations/0035_pronunciation_feedback_rejections.sql). Correct only missing comments on automatic or manual retry, including after reopening. Never log rejected text or resend it. Reset reasons on success, changes to exclusions or a fresh assessment. Release removes private results.
- Local simulated tests cover a corrected fluency comment, preserved pronunciation, a manual retry after reopening, browser and API diagnostics and unchanged Azure usage. The [deployed frontend](deploy/render.md#staging-results-for-pr-80) contains both reason fields. Live provider validation remains open.

### Step 23B.1d.4 AI-assisted overall feedback

The owner requested an optional update after the pronunciation check revised pacing and pronunciation but left the practice goal unchanged. [Deployment and schema verified on 1 January 2027](deploy/render.md#staging-results-for-pr-94) · [Teacher workflow](docs/speaking-transcriber.md#update-overall-feedback) · [Staging checks](deploy/render.md#verify-overall-feedback)

- Offer **Suggest update** on ready, authorized Groq previews in Tools and courses. Compare all four IELTS comments against the last reviewed set. A changed criterion triggers a reminder, never an automatic provider call.
- The [overall endpoint](backend/src/overall.rs) reads the requested saved revision, sends only those comments and rechecks ownership, enrollment, consent generation and version before returning a suggestion. Both speaking editors save to `speaking_reviews.content` and use the same row’s `version`. Keep the existing Groq slots and qualitative comment validation. No new key, audio upload, Azure check, background job or notification.
- [PR #94](https://github.com/nglphucvinh/english-teaching-platform/pull/94) review follow-up added [migration 0040](backend/migrations/0040_overall_suggestion_budget.sql). Reserve up to 10 calls per review per UTC day before dispatch, including retries. Rejected requests and busy slots do not spend the allowance. Older editors that omit `overall` preserve stored Undo unless the teacher changes the overall wording.
- The [editor](frontend/src/overall.rs) discards stale or unaccepted suggestions. Accepting or undoing resets review approvals. The private draft keeps one [undo step](feedback/src/refinement.rs) and the original reminder state. Manual overall edits clear the step. Returning a course review clears private history.
- Five local Chrome walkthroughs passed with disposable PostgreSQL, synthetic audio and simulated providers. After Sourcery review, all 150 default Rust tests and three targeted Chrome walkthroughs passed. Course and Tools checks covered comparison, failure recovery, replacement, manual edits and Undo after reopening. The overall suggestion fit at 320, 375 and 1280 CSS pixels. Live Groq quality, latency, cost and tutor validation remain open.

### Steps 23B.1d.5a and 23B.1d.5b — Feedback style

Teachers reported that new IELTS learners could struggle with the wording of feedback. The teacher chooses the style for each review. Never infer a reading level from a Speaking band. [Teacher guide](docs/speaking-transcriber.md#choose-the-feedback-style) · [Rollout checks](deploy/render.md#verify-feedback-style)

- **5a** uses one unchecked Groq option and a local example in Tools and courses. [Migration 0041](backend/migrations/0041_speaking_feedback_style.sql) preserves the initial choice across duplicate submissions, background work and retries. The active style lives in the versioned private draft. Existing drafts default to Standard English. Apply the same guidance to answer notes, criteria, overall suggestions and Groq coaching on Azure evidence. No extra initial call.
- **5b** adds a [comparison in the editor](frontend/src/feedback_style.rs). An explicit preview sends only current feedback, including teacher edits, through the [authorized suggestion endpoint](backend/src/overall.rs). Rewrites share the existing limit of ten requests per review per UTC day with overall suggestions. Unaccepted text stays in memory. Teachers choose changes individually or select all. Nothing starts checked.
- Apply and Undo reset approval and sharing. Keep one previous set of comments and tracking until another text edit. The private snapshot excludes recordings, transcripts, times and grading. Subsequent pronunciation checks offer replacements for curated drafts. A style change invalidates cached Groq wording and outstanding coaching claims while keeping Azure evidence and exclusions. Release omits all private tracking.
- Local checks passed with 152 workspace tests on disposable PostgreSQL and seven Azure worker tests. Six Chrome walkthroughs passed with synthetic audio and simulated providers, including both rewrite directions, selective acceptance, Undo after reopening, manual mode and layout checks from 320 to 1280 CSS pixels. After Sourcery review, all 153 workspace tests and both targeted Chrome walkthroughs passed. The follow-up covered concurrent retries, stale comparisons, preserving teacher-supplied numbers and band references, sending the saved note and retaining Undo across timestamp edits.
- [Staging verification](deploy/render.md#staging-results-for-pr-96) confirmed the false default, non-null Boolean and validated Groq-only constraint. The read-only check used Neon HTTPS after the direct PostgreSQL connection timed out. Live readability, preservation of meaning, privacy, latency, cost and tutor validation remain open.

### Steps 23B.1d.6a–6d — Feedback from corrected transcripts

- The [shared editor](frontend/src/transcript_feedback.rs) supports Tools and course Groq reviews. Teachers can request a suggestion for one saved answer (6a), compare a batch and apply individual changes (6b), include organization, vocabulary and grammar (6c), or paste, compare, restore and undo transcripts (6d). Preserve the full Whisper text. Older edited drafts start at their saved version. Recheck a student's transcript against the audio before using it.
- [Saved evidence selection](backend/src/transcript_feedback.rs) uses only relevant questions and current transcripts. Criterion requests use all nonempty answers. Share the ten daily attempts with overall and style previews. Keep Standard or A2, owner and enrollment checks, consent, version checks and private release boundaries. No new Azure check, transcription, migration or configuration.
- Preserve recognized pacing verbatim. Append organization advice when an edited comment has no reliable split. Keep pronunciation, scores, timing and word review intact. Offer the overall goal as a separate teacher request after approval. Changes reset review, sharing and scoring approval. [Private draft history](feedback/src/transcript.rs) holds the starting text, comparison keys and bounded undo. Pending suggestions stay in the mounted editor.
- Local validation passed with 157 workspace tests on disposable Postgres, seven Azure worker tests and six Chrome workflows using synthetic audio and simulated providers. The walkthroughs cover manual mode, single-answer retry and Undo after reopening, a stale response, batch selection, unchanged pacing and layout down to 320 CSS pixels. Changed answers start checked for generation. The teacher explicitly selects which proposed changes to apply.
- [PR #98](https://github.com/nglphucvinh/english-teaching-platform/pull/98) merged at `2dbbbf3` on 1 January 2027. [Render staging checks](deploy/render.md#staging-results-for-pr-98) confirmed both deployments, offline speech startup, healthy API and database responses through both hosts, and the transcript controls in the integrity-checked bundle. The existing private JSON format supports this feature without a migration. Neon was verified through 0041 for that release.
- The Sourcery follow-up clarified that keeping only IELTS comments preserves answer reminders. Four focused Rust tests and both Chrome walkthroughs passed, covering exact saved evidence, selection of changed answers and preservation of teacher notes.
- [Live Groq and teacher checks](deploy/render.md#verify-transcript-updates) remain open in both workflows. Step 23B.1e should check student transcripts against audio, helpfulness, false corrections and cost.

### Steps 23B.1d.7a–7d — Private review folders

- **7a** [Migration 0042](backend/migrations/0042_private_speaking_folders.sql) adds teacher-owned folders to Tools only. Reviews have one optional folder. Existing recordings remain Ungrouped. Labels stay out of enrollment, provider requests and course feedback.
- **7b** Drag to an explicit destination or use Move on one or several reviews. Undo restores mixed origins. Independent placement versions keep moves separate from draft saves and processing. A stale or foreign item aborts the batch.
- **7c** Default to keeping all reviews. Recheck membership, saved versions and processing before destructive confirmation. Reuse single-review deletion and the five-minute private storage cleanup path.
- **7d** Keep search, part, sort and location while opening a review. New uploads inherit the selected folder, with an override and inline creation. Small screens use the folder selector and Move.
- Local verification passed 159 workspace tests plus an additional upload ownership and retry test, seven Chrome walkthroughs using synthetic recordings and simulated providers, and seven Azure helper tests. Folder checks cover 320–1280 CSS pixels, drag, picker, Undo, first-folder creation, safe deletion, same-count replacement in another tab, blocked deletion during processing and queued cleanup.
- Sourcery resolved all three threads after [`13cd64e`](https://github.com/nglphucvinh/english-teaching-platform/commit/13cd64e4effdd067648a8a21cfd66c15da57f1c4). Private deletion requires the current folder version, synchronous pronunciation checks block permanent folder deletion and unchanged placements retain their versions in mixed moves. The follow-up passed 162 workspace tests and two Chrome walkthroughs.
- [PR #100](https://github.com/nglphucvinh/english-teaching-platform/pull/100) merged at `493b876` on 1 January 2027. Main CI passed and the owner confirmed deployment to Render staging. [Public checks on 2 January](deploy/render.md#staging-results-for-pr-100) confirmed healthy API and database responses through both hosts, anonymous access restrictions and the folder controls in the integrity-checked frontend.
- [Staging Neon verification](deploy/render.md#staging-results-for-pr-100) on 2 January 2027 confirmed migration 0042 on the `production` branch of `etp-staging`. All 41 SQLx versions and SHA-384 checksums matched `493b876` with zero failures. The read-only check covered the folder table, ownership and course restrictions, both indexes, the three review columns and the status view.
- [Run the signed-in walkthrough](deploy/render.md#verify-private-review-folders), including teacher isolation, a physical phone and R2 cleanup. No new provider configuration is required.

### Steps 23B.1d.8a and 8b — Guided pronunciation review

On 2 January 2027 the owner approved the [desktop and phone review design](docs/azure-pronunciation.md#compare-azure-and-whisper) after the [Chivox comment on PR #78](https://github.com/nglphucvinh/english-teaching-platform/pull/78#issuecomment-8241385508). The motivating case was a hesitation followed by “some” recognized as “awesome”. Compare original recognition results without using either as a script. Keep Azure unscripted, leave prosody off and defer a second assessment provider.

- **8a** New Groq previews in Tools and courses request word timestamps once, in the existing transcription upload. [Migration 0043](backend/migrations/0043_whisper_words.sql) stores the optional track privately until withdrawal, release or deletion. Missing timings never trigger a backfill. Speaking homework, manual reviews and OpenAI keep their existing paths.
- **8b** The review opens on **Wording differs** when a candidate overlaps a different Whisper word clearly. A teacher can replay the phrase, expand the word, exclude or restore that occurrence and switch to **All**. Exclusions keep original occurrence indices across views. Revision checks and the coaching payload stay unchanged. The full timing track never goes to the browser. Corrections, automatic coaching preferences, teacher edits and IELTS bands remain independent.
- Local verification passed with 165 active workspace tests, seven offline Azure tests, formatting, Clippy and Trunk. Five Chrome workflows used synthetic recordings and simulated providers. They covered background and saved results, teacher edits, the 26th word across views, manual fallback and mobile comparisons at 320 and 375 CSS pixels.
- [PR #103](https://github.com/nglphucvinh/english-teaching-platform/pull/103) review follow-up added database cleanup for release and consent withdrawal by older API replicas during rollout. Preserve internal apostrophes and hyphens when comparing words. Straight and curly apostrophes are equivalent.
- Both Sourcery findings were resolved. The final workspace run passed 167 active tests, including the older replica updates and contraction comparisons. PR #103 merged into `main` at `03d124d` on 2 January 2027. Main CI passed and the owner confirmed deployment to Render staging.
- [Staging verification](deploy/render.md#staging-results-for-pr-103) confirmed both health endpoints, anonymous access restrictions and guided review labels in the integrity-checked frontend. The read-only Neon check matched all 42 versions and SHA-384 checksums through 0043 with zero failures. The nullable JSONB column, validated privacy constraint and enabled cleanup trigger matched the merged migration.
- [Run the signed-in walkthrough](deploy/render.md#verify-pronunciation-word-review) with synthetic speech in Tools and a course. Validate the provisional 80 ms and 70% overlap thresholds against tutor judgments, false alarms, missed disagreements and time spent reviewing. Use the same clip in both views. Keep alternative phoneme estimates, matching teacher corrections and paid prosody outside 8a and 8b.

### Step 23B.1d.8c — Private sound details

On 2 January 2027 the owner approved the [sound review design](docs/azure-pronunciation.md#inspect-sound-details) following [live Azure validation](docs/azure-pronunciation.md#live-sound-validation). The SDK returned five candidate sounds for all 326 phonemes in three synthetic clips. In “warm”, a low /w/ score coexisted with a leading /w/ match. In “prefer”, two sounds tied. Keep Azure unscripted, prosody off and Chivox deferred.

- New checks request IPA and five matches in one assessment. [PR #105](https://github.com/nglphucvinh/english-teaching-platform/pull/105) review identified that older replicas reject unknown cue fields. [Migration 0044](backend/migrations/0044_pronunciation_sound_details.sql) keeps the original evidence JSON unchanged and stores bounded sound details in a separate nullable column on the same private row. Fresh, cached and background results expose the same details to the owner. No backfill, additional provider call or extra quota reservation.
- The [shared review](frontend/src/pronunciation/sounds.rs) in Tools and courses checks wording first. Sound details start closed. Avoid preselecting a sound when wording differs or several scores share the minimum. Selection affects only the display. Preserve phrase replay, occurrence indices, revisions, teacher edits and IELTS bands.
- Groq keeps its existing single lowest sound field, now in IPA for new checks. Alternative matches and the full sequence stay private to the teacher. Avoid automated sound error labels or band changes. Assess intelligibility in context during tutor validation.
- Local verification covered 169 active workspace tests, ten offline worker tests, the native Speech SDK 1.53.2 and FFmpeg probe, formatting, Clippy, WASM and Trunk. Five Chrome workflows used synthetic recordings and simulated providers. Checks included keyboard selection, 320, 375 and 1280 pixel layouts, saved assessments and coaching privacy.
- Sourcery confirmed all three findings addressed. PR #105 merged into `main` at `6ab8b8a` on 2 January 2027. Main CI passed and the owner confirmed the Render staging deployment.
- [Staging verification](deploy/render.md#staging-results-for-pr-105) confirmed healthy API and site endpoints, anonymous access restrictions and integrity-checked frontend assets with the new and legacy labels. The read-only Neon check matched all 43 SQLx versions and SHA-384 checksums through 0044 with zero failures. The nullable JSONB column had no default and the validated constraint matched the migration.
- Next, [verify signed-in sound review](deploy/render.md#verify-pronunciation-sound-details) in Tools and a course. Check a physical phone and compare the same recording with and without sound details for teacher review time, useful clues and misleading matches. The live SDK probe did not measure classroom accuracy or actual quota use.

### Steps 23B.1d.9a–9e — Automatic Part 1 review

- [PR #107](https://github.com/nglphucvinh/english-teaching-platform/pull/107) merged at `8fcb21c` on 2 January 2027. [Both Render services went live on that commit](deploy/render.md#staging-results-for-pr-107). The API passed its offline speech startup check. Read-only Neon verification matched all 45 SQLx versions and checksums through 0046.
- Only new **Tools → Speaking Assessment → Part 1** Groq private previews use the [automatic workflow](docs/speaking-transcriber.md#automatic-part-1-review). Select the full 1–180 seconds by default or isolate learner speech. Above three minutes, prompt for timestamps now or after saving. Unknown duration defers selection. Groq transcribes the full recording. Azure receives only the chosen interval.
- The [server](backend/src/part_one.rs) saves progress, updates fluency and pronunciation, then writes the overall goal from the four saved comments. The teacher verifies the transcript and examples, can exclude or restore individual occurrences and regenerates only when needed. Keep teacher wording, practice scores and a single private preview notification per run.
- Sourcery marked both retry findings resolved in `c814ffe`. Workers renew their lease before provider calls. A retry can reuse a validated response for the same draft version, stage and targets even at the daily suggestion limit. An interrupted request without a saved response may still cost quota.
- Local verification included 175 workspace tests, eight Chrome scenarios with mock providers and ten offline worker tests. Staging verification covered the signed-in form, public endpoints and published assets. [Live provider and phone validation](deploy/render.md#verify-automatic-part-1-review) remains open before tutor evaluation.

### Backend logging policy

- The owner requested consistent severity across the backend in PR #80. Successful provider calls use `INFO`. Planned retries, busy operations and rate limits use `WARN`, including a final rate limit. Failed validation after retry, rejected credentials and other terminal failures use `ERROR`. Keep the browser warning and teacher reference unchanged.
- Classify failures at the operation that knows the cause. Avoid generic duplicate HTTP errors. A 200 response can contain an unsuccessful Groq comment, and a 502 can reflect provider throttling. Keep diagnostic fields independent of private user content and provider payloads.
- Groq and OpenAI preview and transcription, Azure pronunciation and Resend invitations share this policy. Azure passes fixed cancellation codes to Rust. Logging adds no retries, quota use or migration beyond 0035. For all modules use `RUST_LOG=english_platform_backend=info`. A coaching-only directive covers just Groq pronunciation.
- Local checks passed with 128 workspace tests, four browser scenarios and seven Azure worker tests. Tests use simulated providers and verify retry severity, redaction, and one error per failed health check. Render confirmed both offline speech checks and API startup. Compare [live retry outcomes](deploy/render.md#backend-log-levels) with the local tests when the next validation failure occurs.
