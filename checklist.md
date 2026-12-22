# English Teaching Platform checklist

**In progress — Step 18, Oracle ARM64 support and live deployment checks.**

Use this file to track delivery. Check off work once it is verified and merged into `main`. Link the relevant PR beside the completed item and update the next step above. See [project memory](PROJECT_STATUS.md) for implementation details and the [BRD](BRD.md) for product requirements.

## Completed foundation

- [x] Rust backend and frontend with Axum and Leptos
- [x] PostgreSQL and SQLx migrations
- [x] Authentication, public student registration API and role-based access
- [x] Teacher workspace for creating and listing draft courses
- [x] Student workspace for viewing enrolled courses and published lessons ([#1](https://github.com/nglphucvinh/english-teaching-platform/pull/1))
- [x] Basic backend tests and local demo data ([#2](https://github.com/nglphucvinh/english-teaching-platform/pull/2))
- [x] GitHub Actions CI, Sourcery reviews and Renovate dependency updates
- [x] Run full CI once per PR update and retain automatic Rust formatting ([#22](https://github.com/nglphucvinh/english-teaching-platform/pull/22)).
- [x] IELTS target band and course duration validation ([#11](https://github.com/nglphucvinh/english-teaching-platform/pull/11))

## Critical priority — First usable teaching milestone

### Step 7 — Account management and admin workspace

Merged in [PR #18](https://github.com/nglphucvinh/english-teaching-platform/pull/18) on 20 December 2026.

Backend

- [x] Provide a way to create the first administrator.
- [x] Let administrators list and search users.
- [x] Let administrators create and edit teacher and student accounts.
- [x] Support account activation and deactivation.
- [x] Restrict role changes to authorized administrators. Keep public registration student-only.
- [x] Record important administrator actions in an audit log.

Frontend

- [x] Replace the admin placeholder with a dashboard and searchable user list.
- [x] Add forms for creating and editing users, managing roles and changing account status.
- [x] Add browser registration for students.
- [x] Add teacher and student profiles.

Verification

- [x] Run database-backed integration tests for account creation and management.
- [x] Verify students and teachers cannot access admin actions or grant themselves elevated roles.
- [x] Verify deactivated users cannot sign in or use an existing session.

Teacher invitation follow-up

- [ ] Merge [PR #37](https://github.com/nglphucvinh/english-teaching-platform/pull/37) for optional [teacher invitation emails](README.md#teacher-invitation-emails). Local tests cover delivery failure, resend, expiry and single use.
- [ ] [Verify delivery on staging](README.md#verify-delivery-on-staging) with a test mailbox. Confirm that a resend invalidates the first link, setup works once and the teacher can sign in.

### Step 8 — Course lifecycle

Merged in [PR #19](https://github.com/nglphucvinh/english-teaching-platform/pull/19) on 20 December 2026.

- [x] Let teachers edit their courses, activate drafts and archive courses.
- [x] Verify draft and archived courses stay hidden from students.

### Step 9 — Student enrollment

Merged in [PR #20](https://github.com/nglphucvinh/english-teaching-platform/pull/20) on 20 December 2026.

- [x] Let teachers and administrators enroll students and remove them from courses.
- [x] Verify enrollment grants access to active courses and removal revokes it.

### Step 10 — Lessons and materials

Merged in [PR #21](https://github.com/nglphucvinh/english-teaching-platform/pull/21) on 20 December 2026.

- [x] Let teachers create, edit, order and publish lessons.
- [x] Let teachers attach materials and enrolled students open them.
- [x] Verify students can only access published lessons and materials in their courses.

### Milestone acceptance test

Run this in the browser with fresh accounts, without demo data or manual database edits.

- [x] Sign in as the administrator and create a teacher account ([#18](https://github.com/nglphucvinh/english-teaching-platform/pull/18)).
- [x] Register a student through the browser ([#18](https://github.com/nglphucvinh/english-teaching-platform/pull/18)).
- [x] Sign in as the teacher and create and activate a 16-month IELTS course ([#19](https://github.com/nglphucvinh/english-teaching-platform/pull/19)).
- [x] Enroll the student in the course ([#20](https://github.com/nglphucvinh/english-teaching-platform/pull/20)).
- [x] Create a lesson, attach materials and publish it ([#21](https://github.com/nglphucvinh/english-teaching-platform/pull/21)).
- [x] Sign in as the student and open the course, lesson and materials ([#21](https://github.com/nglphucvinh/english-teaching-platform/pull/21)).

## High priority

### Step 11 — Curriculum proposals

Merged in [PR #23](https://github.com/nglphucvinh/english-teaching-platform/pull/23) on 20 December 2026.

- [x] Let teachers submit a teaching plan with duration, objectives and an ordered lesson sequence. Show feedback and allow resubmission after a revision request.
- [x] Let administrators review proposals, request changes with notes, approve a snapshot and publish it separately.
- [x] Let teachers reuse a published curriculum as an independent draft course with editable draft lessons.
- [x] Verify role and ownership checks, stale review protection and isolation of proposals, approved curricula and delivered courses.

### Step 12 — Assignments

Merged in [PR #25](https://github.com/nglphucvinh/english-teaching-platform/pull/25) on 21 December 2026.

- [x] Let teachers assign work to the whole class or one enrolled student with a deadline and an optional resource.
- [x] Let students see deadlines, submit text or files and track their own attempts.
- [x] Let teachers return comments and scores or request corrections. Preserve earlier submissions and feedback.
- [x] Verify private access, enrollment revocation, late work, retry safety and competing submissions or reviews.

### Step 13 — Shared calendar

Merged in [PR #27](https://github.com/nglphucvinh/english-teaching-platform/pull/27) on 21 December 2026.

- [x] Show lessons, exams, mock exams, activities and assignment deadlines across enrolled courses.
- [x] Schedule class and individual events with locations, notes, reminders and optional Google Meet links for one-to-one lessons.
- [x] Support weekly lessons, rescheduling, cancellation and completion.
- [x] Verify private event visibility, enrollment removal, deadline synchronization and conflicting edits.

### Step 14 — Assessment and grading

Merged in [PR #28](https://github.com/nglphucvinh/english-teaching-platform/pull/28) on 21 December 2026.

- [x] Let teachers draft and publish IELTS exams, mock exams and quizzes with skill categories, points and rubrics.
- [x] Let enrolled students answer questions and submit their work. Keep answer keys private.
- [x] Score objective answers on the server and let teachers grade writing and speaking, give feedback and record an indicative IELTS band.
- [x] Show students their own results and grade history. Verify grading, enrollment restrictions and conflicting writes.

### Step 15 — Attendance and progress reports

Merged in [PR #29](https://github.com/nglphucvinh/english-teaching-platform/pull/29) on 21 December 2026.

- [x] Let teachers and administrators record and correct attendance for class and individual calendar occurrences.
- [x] Show students their own attendance, lesson progress, vocabulary, homework, skill results, feedback and IELTS goals.
- [x] Give teachers class summaries, attendance trends, individual reports and areas for follow-up.
- [x] Verify privacy, enrollment removal, conflicting edits and report calculations.

## Medium priority

### Step 16 — Speaking homework and transcript review

Merged in [PR #30](https://github.com/nglphucvinh/english-teaching-platform/pull/30) on 21 December 2026.

- [x] Let teachers assign speaking homework and students record or upload audio, preview it and submit corrections.
- [x] Provide private playback for the student and course teacher.
- [x] Generate optional draft transcripts for teacher review and share only teacher-approved text with feedback.
- [x] Verify privacy, retry behavior, provider failures and manual review without an API key.

### Step 17 — Messaging and notifications

Merged in [PR #32](https://github.com/nglphucvinh/english-teaching-platform/pull/32) on 21 December 2026.

- [x] Support private teacher–student conversations and assignment comments, class announcements and published lesson discussions.
- [x] Show in-app notifications, unread counts, read controls and notification preferences.
- [x] Let participants block senders and report messages for administrator review.
- [x] Verify recipient privacy, enrollment removal, course lifecycle, retry behavior and notification visibility.

### Step 18 — Production deployment

Deployment tooling merged in [PR #33](https://github.com/nglphucvinh/english-teaching-platform/pull/33) on 21 December 2026 UTC (`61b5c52`). See the [deployment guide](deploy/README.md). Production deployment remains disabled.

- [x] Choose Cloudflare R2 Standard for private production lesson materials. Keep file metadata and access rules in PostgreSQL.
- [x] Merge the Linux deployment package, gated workflow and offline backup and restore scripts. Verify the packaged HTTPS stack in CI.
- [x] Implement signed multipart lesson uploads with ownership, version, quota and file checks. Keep downloads behind the authenticated API.
- [x] Verify a 101 MiB synthetic deck, part retries, private downloads and revocation against local RustFS. Rehearse a database and object restore locally.
- [x] Select [Oracle Cloud Always Free](PROJECT_STATUS.md#production-hosting) for the application and database, targeting Ampere A1 Flex.
- [ ] Build and test ARM64 releases, retain x86-64 support and reject packages for the wrong host architecture ([PR #35](https://github.com/nglphucvinh/english-teaching-platform/pull/35)).
- [ ] Confirm home region, Always Free capacity and domain. Provision the ARM64 VM, configure networking and verify the staging release on the instance.
- [ ] Configure production secrets and protect the GitHub production environment. Keep deployment disabled until staging checks pass.
- [ ] Create a private R2 bucket, disable public access, restrict CORS to the exact site origin and scope the API credentials to that bucket. Configure all replicas using the [storage guide](deploy/README.md#2-configure-private-storage).
- [ ] Test a deck larger than 100 MB, interrupted uploads, authorized downloads and access revocation against R2. Verify the 200 MiB upload limit and per-course quotas.
- [ ] Configure incomplete multipart cleanup, usage and cost alerts, and a coordinated database and object backup. Test a restore before launch.
- [ ] Decide retention and deletion periods for speaking recordings and transcripts. Verify playback and microphone access over HTTPS, then test approved sample audio with the [optional transcription service](README.md#speaking-api-and-deployment) and usage alerts.
- [ ] Approve retention for messages, reports and backups. Enable the deployment workflow, approve the release and verify the public hostname, HTTPS, login and rollback.

## Deferred performance work

- [ ] Revisit [directory substring search](https://github.com/nglphucvinh/english-teaching-platform/pull/18#discussion_r4990911591) when directory size or measured latency warrants it. Preserve literal matching and pagination when evaluating indexes.
