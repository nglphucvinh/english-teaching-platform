# English Teaching Platform checklist

**Step 10 — Lessons and materials in progress on `codex/lessons-and-materials`.**

Use this file to track delivery. Check off work once it is verified and merged into `main`. Link the relevant PR beside the completed item and update the next step above. See [project memory](PROJECT_STATUS.md) for implementation details and the [BRD](BRD.md) for product requirements.

## Completed foundation

- [x] Rust backend and frontend with Axum and Leptos
- [x] PostgreSQL and SQLx migrations
- [x] Authentication, public student registration API and role-based access
- [x] Teacher workspace for creating and listing draft courses
- [x] Student workspace for viewing enrolled courses and published lessons ([#1](https://github.com/nglphucvinh/english-teaching-platform/pull/1))
- [x] Basic backend tests and local demo data ([#2](https://github.com/nglphucvinh/english-teaching-platform/pull/2))
- [x] GitHub Actions CI, Sourcery reviews and Renovate dependency updates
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

### Step 8 — Course lifecycle

Merged in [PR #19](https://github.com/nglphucvinh/english-teaching-platform/pull/19) on 20 December 2026.

- [x] Let teachers edit their courses, activate drafts and archive courses.
- [x] Verify draft and archived courses stay hidden from students.

### Step 9 — Student enrollment

Merged in [PR #20](https://github.com/nglphucvinh/english-teaching-platform/pull/20) on 20 December 2026.

- [x] Let teachers and administrators enroll students and remove them from courses.
- [x] Verify enrollment grants access to active courses and removal revokes it.

### Step 10 — Lessons and materials

- [ ] Let teachers create, edit, order and publish lessons.
- [ ] Let teachers attach materials and enrolled students open them.
- [ ] Verify students can only access published lessons and materials in their courses.

### Milestone acceptance test

Run this in the browser with fresh accounts, without demo data or manual database edits.

- [x] Sign in as the administrator and create a teacher account ([#18](https://github.com/nglphucvinh/english-teaching-platform/pull/18)).
- [x] Register a student through the browser ([#18](https://github.com/nglphucvinh/english-teaching-platform/pull/18)).
- [x] Sign in as the teacher and create and activate a 16-month IELTS course ([#19](https://github.com/nglphucvinh/english-teaching-platform/pull/19)).
- [x] Enroll the student in the course ([#20](https://github.com/nglphucvinh/english-teaching-platform/pull/20)).
- [ ] Create a lesson, attach materials and publish it.
- [ ] Sign in as the student and open the course, lesson and materials.

## High priority

- [ ] **Step 11 — Curriculum proposals.** Let teachers submit proposals and administrators request revisions, approve and publish reusable curricula.
- [ ] **Step 12 — Assignments.** Let teachers assign work, students submit it and teachers return feedback.
- [ ] **Step 13 — Calendar.** Schedule lessons, exams, mock exams and homework deadlines. Support Google Meet links for one-to-one lessons.
- [ ] **Step 14 — Assessment.** Support IELTS exams, mock exams, quizzes and grading.
- [ ] **Step 15 — Progress.** Track attendance and show progress reports on teacher and student dashboards.

## Medium priority

- [ ] **Step 16 — Speaking homework.** Accept audio uploads and generate draft transcripts for teacher review and correction.
- [ ] **Step 17 — Communication.** Add notifications and messaging for teachers and students.
- [ ] **Step 18 — Production deployment.** Select hosting, configure production secrets and set up continuous deployment with protected GitHub environments.

## Deferred performance work

- [ ] Revisit [directory substring search](https://github.com/nglphucvinh/english-teaching-platform/pull/18#discussion_r4990911591) when directory size or measured latency warrants it. Preserve literal matching and pagination when evaluating indexes.
