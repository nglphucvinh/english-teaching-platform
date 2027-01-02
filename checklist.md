# English Teaching Platform checklist

**Steps 18 and 23 in progress** · [Reading and Writing practice](deploy/render.md#staging-results-for-pr-50), the [Speaking Transcriber](README.md#speaking-transcriber) and [Teacher Tools with background checks and notifications](deploy/render.md#staging-results-for-prs-88-to-92) are on Render staging. [Steps 23B.1d.5a and 23B.1d.5b are deployed and migration 0041 is verified](deploy/render.md#staging-results-for-pr-96). [Steps 23B.1d.6a–6d are deployed in PR #98](deploy/render.md#staging-results-for-pr-98). Test [transcript updates](deploy/render.md#verify-transcript-updates), [feedback style](deploy/render.md#verify-feedback-style), [overall feedback](deploy/render.md#verify-overall-feedback), [pronunciation word review](deploy/render.md#verify-pronunciation-word-review) and Praat fallback, then [test speaking notifications](deploy/render.md#verify-speaking-notifications-on-staging) before Step 23B.1e tutor validation and Listening. Production remains disabled.

**[Private review folders](docs/speaking-transcriber.md#organize-private-reviews)** · [Steps 23B.1d.7a–7d are deployed on Render staging in PR #100](deploy/render.md#staging-results-for-pr-100). The [signed-in folder walkthrough](deploy/render.md#verify-private-review-folders) remains open.

**[Guided pronunciation review](docs/azure-pronunciation.md#compare-azure-and-whisper)** · [PR #103 is deployed on Render staging and migration 0043 is verified](deploy/render.md#staging-results-for-pr-103). The [signed-in walkthrough](deploy/render.md#verify-pronunciation-word-review) remains open.

**[Step 23B.1d.8c · Sound details](docs/azure-pronunciation.md#inspect-sound-details)** · [PR #105 is deployed on Render staging and migration 0044 is verified](deploy/render.md#staging-results-for-pr-105). [Check new and saved assessments](deploy/render.md#verify-pronunciation-sound-details) in Tools and a course.

**[Steps 23B.1d.9a–9e · Automatic Part 1 review](docs/speaking-transcriber.md#automatic-part-1-review)** · [PR #107 is live on Render staging and Neon migrations 0045 and 0046 are verified](deploy/render.md#staging-results-for-pr-107). The signed-in upload form showed automatic selection. [Live processing and physical phone checks](deploy/render.md#verify-automatic-part-1-review) remain open.

**Planned work** · [Steps 19–29](#ielts-learning-roadmap) · [Top ten release priorities](BRD.md#next-release-priorities)

Use the [flowcharts](docs/flows/README.md) to trace each workflow and this checklist to track delivery. Check off work once it is verified and merged into `main`. Link the relevant PR beside the completed item and update the next step above. See [project memory](PROJECT_STATUS.md) for implementation details and the [BRD](BRD.md) for product requirements.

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

- [x] Merge [PR #37](https://github.com/nglphucvinh/english-teaching-platform/pull/37) for optional [teacher invitation emails](README.md#teacher-invitation-emails). Local tests cover delivery failure, resend, expiry and single use.
- [x] Confirm initial delivery to the Resend account mailbox using `onboarding@resend.dev`.
- [x] Confirm delivery from `noreply@mail.ourenglishdesk.fyi` to a mailbox other than the Resend account email.
- [x] [Test invitation links on staging](README.md#verify-delivery-on-staging). Resending invalidated the original link. The replacement worked once, and teacher sign-in still worked after reuse attempts. See [staging results](deploy/render.md#teacher-invitation-email).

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

Start with the [Render, Neon and R2 setup guide](deploy/render.md). Use synthetic data on staging. Production remains disabled.

#### Decisions and existing tooling

- [x] Select a Render Static Site for Leptos, a Render Web Service for Axum and Neon PostgreSQL 18 for staging. Use Singapore for the API and database. See [hosting decision](PROJECT_STATUS.md#production-hosting).
- [x] Choose private Cloudflare R2 Standard for lesson files, homework and audio. Keep metadata and permissions in PostgreSQL.
- [x] Implement signed multipart lesson uploads with ownership, version, quota and file checks. Keep downloads behind the authenticated API. Verify a 101 MiB synthetic deck, retries, revocation and a local restore ([PR #33](https://github.com/nglphucvinh/english-teaching-platform/pull/33)).
- [x] Retain the gated Linux deployment and backup scripts as a fallback. Verify ARM64 and x86-64 packages in CI ([PR #35](https://github.com/nglphucvinh/english-teaching-platform/pull/35)).

#### Staging

- [x] Link [Neon staging](deploy/render.md#1-use-the-linked-neon-database) and verify direct and pooled connections. Rehearse migrations and administrator setup on local PostgreSQL 18.
- [ ] Check MFA on the Render, Neon, Cloudflare and Resend accounts. Review spending limits and alerts.
- [x] Apply all 19 migrations through 0020 and [bootstrap the first staging admin](deploy/render.md#create-the-first-administrator). Verify checksums, the active administrator and the bootstrap audit entry.
- [x] Configure staging R2 credentials for `etp-staging-files` in the Mac login Keychain. Verify a signed multipart upload, authenticated readback and deletion against Cloudflare R2.
- [x] Confirm disabled public access and the enabled one-day incomplete multipart cleanup rule in Cloudflare.
- [ ] Confirm [R2 token scope](deploy/render.md#2-create-private-storage) is limited to the staging bucket.
- [x] Complete the first deployment of the [Render API](deploy/render.md#3-deploy-the-api) in Singapore at `360342f`. Verify [HTTPS and Neon health](https://etp-api-staging.onrender.com/api/health), rejection of anonymous access and removal of a temporary R2 object by the deployed worker.
- [x] Deploy the [staging site](https://etp-web-staging.onrender.com) at `360342f`. Verify the Leptos sign-in screen, same-origin API rewrite, student registration, login, authenticated profile and anonymous rejection.
- [x] Configure [R2 CORS](deploy/r2-cors-staging.json) for the exact staging origin. Verify preflight acceptance and rejection, signed PUT, exposed ETag, readback and cleanup.
- [x] Deploy API commit `796f7d5` from [PR #36](https://github.com/nglphucvinh/english-teaching-platform/pull/36) to staging. Verify `private, no-store` on direct and proxied responses, including authenticated and denied requests.
- [x] Verify administrator, teacher and student sign-in, reload and sign-out in Chrome. Publish a PDF through direct R2 upload and compare the enrolled student’s download byte for byte.
- [x] Verify course edits, enrollment, homework, grading, progress, calendar and attendance over staging HTTPS. Confirm access is denied before activation, without enrollment and after revocation. Archive the class and disable the test accounts.
- [x] Verify [PR #40 on staging](deploy/render.md#staging-results-for-pr-40) at `2a1d3d1`. The compressed WebAssembly download shrank by 51%. Neon suspended with the teacher tab open and stayed idle after `/api/live`. Both hosts passed the API checks.
- [x] Merge [PR #41](https://github.com/nglphucvinh/english-teaching-platform/pull/41) and deploy the [redesigned frontend](deploy/render.md#staging-results-for-pr-41) at `a35b3d0`. Verify the live sign-in screen and API routing. Check teacher and student navigation, draft retention and calendar updates with simulated API responses.
- [x] Repeat the [two-account walkthrough](deploy/render.md#test-as-a-teacher-and-student) against the live staging API after the redesign. [Verified on 25 December](deploy/render.md#staging-results-for-pr-45) with lesson access, assignment form preservation after a course rename, calendar choices and removal from the student library after archiving.
- [ ] Measure cold starts, memory and temporary disk usage. Compare Render bandwidth and Neon compute over similar periods using the [idle usage procedure](deploy/render.md#check-idle-usage).
- [x] Upload a 200 MiB PowerPoint deck directly to R2 in Chrome. Verify automatic retry, manual restart, the one-byte-over rejection, download integrity and revoked access.
- [ ] Test course quotas and cleanup after an API restart. Check slow connections against the 15-minute upload window.
- [x] Verify a teacher PDF and 9 MiB and 101 MiB student attachments through Render. Compare downloads by SHA-256 and verify access revocation.
- [x] Record synthetic audio with Chrome microphone permission granted on staging HTTPS. Verify preview, submission, private student and teacher playback, and revoked access with transcription off.
- [ ] Check physical microphone permission and denial on supported devices. Use approved audio and billing alerts for any [optional transcription test](README.md#speaking-api-and-deployment).

- [x] Verify [Cloudflare DNS and Resend](deploy/render.md#teacher-invitation-email) for `mail.ourenglishdesk.fyi`. Redeploy the staging API at `324c3db` ([PR #37](https://github.com/nglphucvinh/english-teaching-platform/pull/37)) with the new sender. Confirm migration 0021 and both health URLs.
- [x] Verify login, role and course list access for the [teacher and student preview accounts](deploy/render.md#test-as-a-teacher-and-student).

#### Before production

- [ ] Agree on retention and deletion for recordings, transcripts, messages, reports and backups. Add scanning and quarantine before accepting untrusted files.
- [ ] Rehearse a coordinated Neon and R2 backup and restore into an isolated project and bucket. Test rollback of both Render services and verify user isolation.
- [ ] Choose the production web hostname and confirm capacity, provider plans and budget. Set up separate production resources, secrets, CORS and monitoring. Document release approval and restrict deployment access.
- [ ] Approve a tested commit and verify HTTPS, login, storage and rollback on the production hostname. Leave the fallback VM workflow disabled.

## IELTS learning roadmap

The owner confirmed Step 19 complete after [PR #46](https://github.com/nglphucvinh/english-teaching-platform/pull/46) merged. Steps 20–22 are complete. Step 23 is in progress. Steps 24–28 are planned improvements. Step 29 is a decision about future scope. Keep Step 18 open independently until its launch checks pass. Feature IDs follow the [BRD delivery sequence](BRD.md#delivery-sequence). Record test evidence and the merged PR with each completed step.

### Step 19 — Autosave, recovery and accessibility

**Critical**

- [x] **F01** Save unfinished assessment answers, essays, homework and teacher feedback. Display the last successful save, connection failures and retry status.
- [x] Recover the latest saved work after reload, disconnection or sign-in by the same authorized user. Test conflicting edits in two tabs, account switching, revoked enrollment and expired attempts. Keep submitted work final.
- [x] Deploy [PR #45](https://github.com/nglphucvinh/english-teaching-platform/pull/45) to both Render staging services at `b88e3b2` with migration 0022. [Verify with both roles](deploy/render.md#staging-results-for-pr-45) that reload and fresh sign-in restore private work, stale edits are blocked and submission or return clears the draft.
- [x] Verify that the learner’s five extra minutes apply to a 30-minute quiz and that recovery preserves the [original deadline](deploy/render.md#staging-results-for-pr-45) without restarting the timer.
- [x] Complete [Step 19 staging cleanup](PROJECT_STATUS.md#step-19-staging-verification) for [PR #45](https://github.com/nglphucvinh/english-teaching-platform/pull/45). Confirm zero remaining drafts, archive the test course and verify both temporary accounts are inactive.
- [x] **F24** The owner confirmed [Step 19](https://github.com/nglphucvinh/english-teaching-platform/pull/45) complete. Accessibility scope includes keyboard navigation, visible focus, screen reader labels, text resizing, contrast, accessible audio controls on desktop and physical mobile devices, and privacy of individual timing settings.

[Local verification](PROJECT_STATUS.md#step-19-local-implementation) covered PostgreSQL, Chrome keyboard navigation and playback, simulated mobile layouts, text resizing and automated accessibility scans. The recorded evidence does not include separate physical-device or manual screen reader results.

### Step 20 — Personalized dashboards and grading

**High** · [Local implementation and test results](PROJECT_STATUS.md#step-20-local-implementation) · [Workspace guide](README.md#personalized-dashboards-and-centralized-grading)

[PR #47](https://github.com/nglphucvinh/english-teaching-platform/pull/47) merged at `91b543b` on 26 December 2026. [Deployment checks](deploy/render.md#staging-results-for-pr-47) confirmed staging health and migration 0023. Functional checks used the local API.

- [x] **F02** Show students the next activity, overdue work, upcoming lessons and recent feedback. Show teachers today's schedule, pending submissions and follow-up needs. Verify useful empty states and direct links to the work.
- [x] **F10** Combine assignments, corrections and assessments across the teacher's courses. Filter by class, student, skill and date. Review audio, save draft feedback, reuse comments and move to the next submission.
- [x] Verify pending counts after grading and resubmission. Test that teachers cannot see another teacher's queue and students cannot see unreleased comments.

### Step 21 — IELTS rubrics and feedback

**High** · [Review guide](README.md#ielts-rubrics-and-feedback) · [Local implementation and test results](PROJECT_STATUS.md#step-21-local-implementation)

[PR #48](https://github.com/nglphucvinh/english-teaching-platform/pull/48) merged at `60b3399` on 26 December 2026. [Deployment checks](deploy/render.md#staging-results-for-pr-48) confirmed staging health, the updated frontend and migration 0024. All 86 active local tests passed, including draft privacy, approval and correction history.

- [x] **F08** Record all four criteria for each of Writing and Speaking. Test Task 1 and Task 2 weighting, incomplete marking and release of teacher-approved practice estimates. Keep course percentages separate.
- [x] **F15** Anchor comments to the submitted text, categorize errors and apply saved feedback. Compare original and revised essays without moving annotations to the wrong version.
- [x] Verify teacher approval, return and correction workflows. Preserve previous attempts and hide draft annotations from students.

### Step 22 — Questions and teaching resources

**High** · [Library guide](README.md#teaching-resources) · [Local implementation](PROJECT_STATUS.md#step-22-local-implementation)

[PR #49](https://github.com/nglphucvinh/english-teaching-platform/pull/49) merged at `0c469d3` on 26 December 2026. [Deployment checks](deploy/render.md#staging-results-for-pr-49) confirmed staging health, the library controls and migration 0025. The 90 active local tests passed. The local walkthrough covered question history, assessment reuse, student scoring and lesson release.

- [x] **F05** Create, search and reuse questions by skill, question type, level and topic. Store answer keys, explanations and marking rules privately. Confirm edits leave existing published papers and prior grades intact.
- [x] **F14** Organize original or licensed documents, passages, audio, images, videos, links and model answers. Track source, usage rights, owner, version and publication state.
- [x] Test permissions for previews, attachments and copied content. Students must only receive material released to them.

### Step 23 — IELTS simulator and practice

**High** · [Practice guide](README.md#ielts-simulator-and-practice) · [Local implementation](PROJECT_STATUS.md#step-23-local-implementation)

[PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50) merged at `9c2f80f` on 26 December 2026. All 95 active local tests passed. A two-account Chrome walkthrough confirmed pause and recovery, Reading scoring, a fresh retry and Writing submission on expiry. The [staging checks](deploy/render.md#staging-results-for-pr-50) confirmed the updated frontend, API health and migration 0026. Step 23 remains open.

- [x] Deliver Reading and Writing practice and timed mocks using published bank questions. Verify attempt limits, pauses, extra time, reconnects, expiry, duplicate submissions and grade isolation locally. [PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50)
- [x] Verify the updated static site, API health and migration 0026 on Render and Neon. [PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50)
- [ ] Repeat the two-role practice walkthrough on staging.

- [ ] **F06** Let teachers set formal assessment attempt limits. Verify timing, accommodations, reconnection, expiry, duplicate submissions and earlier grades across the [three assessment modes](BRD.md#assessment-modes).
- [ ] Let teachers control when students see formal results, explanations and answers. Verify that unreleased material stays private.
- [x] Check Reading passages alongside questions, highlighting, notes, navigation and flags. Verify matching, completion, multiple choice and both Not Given formats. [PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50)
- [x] Verify Academic and General Training Writing tasks, word count, timer and saved drafts. [PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50)
- [ ] Check Listening audio restrictions, map and diagram tasks, practice replay and transcript release.
- [ ] Exercise all three Speaking parts with timed cue card preparation, recording, permission denial, playback, timestamped feedback and approved transcripts.
- [x] **F07** Offer repeatable Reading and Writing practice with optional timing, hints and explanations. Verify that retries leave formal grades unchanged and keep answer keys private. [PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50)
- [ ] Extend the retry and privacy checks to Listening and Speaking, including protected audio and transcripts.

#### Step 23A — Speaking Transcriber

[PR #51](https://github.com/nglphucvinh/english-teaching-platform/pull/51) merged and deployed on 26 December 2026. [Local verification](PROJECT_STATUS.md#step-23a-local-implementation) covered 99 active tests and a two-role walkthrough with synthetic audio and simulated transcription.

- [x] Start in Grading or a course. Select one enrolled student, upload private audio, choose the Speaking part or a full mock and enter the exercise questions.
- [x] Require student permission per recording before external transcription. Test withdrawal, independent manual review, retry handling, revoked access and private playback.
- [x] Correct the transcript by question and add timestamps and feedback. Restore saved work without restoring approval.
- [x] Verify optional teacher-approved Speaking practice estimates, feedback-only release and student access to their own returned work. Preserve formal grades.
- [x] Verify [Render health, frontend controls and Neon migration 0027](deploy/render.md#staging-results-for-pr-51).
- [x] Add [teacher-confirmed deletion](docs/speaking-transcriber.md#deleting-a-review) in [PR #84](https://github.com/nglphucvinh/english-teaching-platform/pull/84). Test Cancel, Escape and the red Delete button locally. Reject unauthorized and stale requests.
- [x] Verify [deletion on Render staging](deploy/render.md#staging-results-for-pr-84). The review row disappeared first and Cloudflare later confirmed that the recording was gone.
- [x] Simulate a storage permission failure in a [disposable bucket](deploy/test-storage.sh). Verify the retry removes only the selected object and clears the job.
- [ ] Verify both roles on staging with synthetic audio. Include [deleting returned feedback](deploy/render.md#verify-speaking-previews-with-two-roles) and checking that the student loses access.

#### Teacher Tools

- [x] Add [Tools → Speaking Assessment](docs/speaking-transcriber.md#private-assessments-in-tools) for teachers in [PR #86](https://github.com/nglphucvinh/english-teaching-platform/pull/86). Offer Parts 1–3 without a course or student. Leave Writing Assessment marked **Coming soon**.
- [x] Verify private playback, automatic previews, manual drafts, pronunciation checks, teacher-entered scores, reopening and deletion locally. Confirm students and other teachers cannot access the recording or draft. [Local test results](PROJECT_STATUS.md#teacher-tools)
- [x] Deploy to [Render staging](deploy/render.md#staging-results-for-pr-86). The owner checked Tools on 31 December 2026.

#### Step 23B — Speaking feedback

[PR #52](https://github.com/nglphucvinh/english-teaching-platform/pull/52) merged at `2e4a969` on 26 December 2026 and deployed to Render staging. [Local verification](PROJECT_STATUS.md#step-23b-provider-switch) covered 104 active tests and a two-role browser walkthrough with a mock provider. [Teacher workflow](README.md#speaking-transcriber).

- [x] Support Groq and OpenAI with provider-specific permission, automatic processing after **Save private preview** or student opt-in, manual review and legacy transcription-only consent.
- [x] Draft a transcript and note per question, overall feedback and editable comments on the four Speaking criteria. Groq offers pronunciation practice from text. The teacher listens to assess pace and pronunciation.
- [x] Verify draft privacy, autosave recovery, review after edits, optional transcript release, teacher-only scores, duplicate saves, withdrawn consent, retries and late responses locally.
- [x] Test Groq transcription and feedback locally with synthetic speech. Verify both answers and four feedback fields.
- [x] Verify [Render health, anonymous access denial, frontend controls and Neon migrations 0028 and 0029](deploy/render.md#staging-results-for-pr-52).
- [ ] Confirm the enabled provider and repeat the [teacher and student walkthrough](deploy/render.md#verify-speaking-previews-with-two-roles) on staging. Cover private previews, manual review and in-app permission.
- [ ] With budget and permission confirmed, validate live provider output with the tutor. Check short and full exercises, mixed speakers, missing answers, transcription mistakes, noisy audio, cost and latency.

#### Step 23B.1a — Local pronunciation benchmark

**Synthetic benchmark merged in [PR #54](https://github.com/nglphucvinh/english-teaching-platform/pull/54)** · [Run the benchmark and read the results](tools/pronunciation/README.md) · [Project memory](PROJECT_STATUS.md#step-23b1a-local-benchmark) · [Roadmap](BRD.md#speaking-transcriber-sequence). The owner prioritized this evaluation before Listening on 27 December 2026.

- [x] Isolate Python tools from the Rust workspace. Pin model revisions, verify downloaded files and run inference offline without student recordings, API keys or database access.
- [x] Generate a clean answer, word substitution, longer pause, noise and digital silence with two synthetic English voices.
- [x] Compare OpenPronounce in reference and free modes, Whisper Phoneme CTC alignment and Praat pitch and pause measurements. Record per-clip timing, peak memory, missed changes and unexpected responses on clean clips.
- [x] Repeat all four modes on the same ten files. Confirm unchanged analysis outputs across both runs and pass five local benchmark tests.
- [x] Advance pause timing alone. Keep phoneme margins and word flags out of the hosted pilot.

#### Step 23B.1b — Public Static Space pilot

**Merged in [PR #59](https://github.com/nglphucvinh/english-teaching-platform/pull/59)** · [Runbook and measurements](tools/pronunciation/PILOT.md) · [Project memory](PROJECT_STATUS.md#step-23b1b-public-static-space-pilot). [Pause Lab](https://nglphucvinh-ielts-pause-lab.static.hf.space/) is live at [a49c7e3](https://huggingface.co/spaces/nglphucvinh/ielts-pause-lab/commit/a49c7e3921dd99695281019eb8a3dcf687f4bdd2).

- [x] Build a browser-only Praat WebAssembly demo for a free public Hugging Face Static Space. Generate the controls locally. Provide playback and timing markers without uploads or scoring.
- [x] Match Python on the three portable controls and ten original synthetic voice recordings. Verify silent input, retry after a failed download, mobile layouts and network activity in local Chrome.
- [x] Reproduce the static build with only the ten public files. Keep the benchmark, WAVs, Docker files, tests and credentials separate.
- [x] Retain the authenticated read-only [Docker fallback](tools/pronunciation/PILOT.md#docker-fallback) and its original synthetic checks. No automatic rerouting of audio.
- [x] Publish on the public Static Space using a local build, the verified runtime and upstream source and license links.
- [x] Verify the signed-out app, Hub embed and narrow layout. Check worker loading, timing, playback, network requests, first load and reload. Record [live results](tools/pronunciation/PILOT.md#live-verification).
- [ ] Measure memory on desktop and physical mobile browsers. Test startup and playback on real mobile devices before rollout.

#### Step 23B.1c — Azure Pronunciation Assessment

[Integration guide](docs/azure-pronunciation.md) · Initial integration merged in PR #72. Use Azure by default for pronunciation and offer local Praat pause checks as the fallback.

- [x] [Check a synthetic spoken answer](docs/azure-pronunciation.md#local-test-result) with the standalone SDK and prosody disabled.
- [x] Preserve Groq transcription, feedback, editable previews and teacher-controlled release. Add a separate, optional check for a learner interval of 1–180 seconds.
- [x] Use the existing platform agreement for teacher uploads and direct Azure checks. Remove new permission requests, checkboxes and send dialogs. Recheck teacher access and enrollment and discard late cues on release.
- [x] Add a bounded decoder, continuous unscripted worker, shared monthly usage limit and teacher-only word cues.
- [x] Verify private visibility, Azure priority, mock replay cues and local Praat fallback with a synthetic three-minute recording in Chrome. Keep classroom recordings away from the public Space.
- [x] [Run the integrated worker on F0](docs/azure-pronunciation.md#integrated-f0-test) using 3.327 s and 34.713 s of synthetic speech. Verify recognition after 30 seconds and the 39 s increase in Azure Monitor against the application reservation.
- [x] [Rehearse the Render install and startup](deploy/render.md#optional-step-23b1c-pronunciation-checks) with a non-root Debian 12 AMD64 container. Verify native SDK construction, FFmpeg output and missing-runtime fallback without consuming Azure quota.
- [x] Confirm both hosted runtime checks in the [PR #75 Render logs](deploy/render.md#staging-results-for-pr-75).
- [ ] Exercise cancellation and service failure recovery on staging. Keep paid prosody off.
- [ ] Verify Praat source distribution, mobile memory and playback.

#### Step 23B.1d — Detailed pronunciation assessment and AI-assisted feedback

- [x] Merge [PR #73](https://github.com/nglphucvinh/english-teaching-platform/pull/73) at `5ecf640` and deploy to [Render staging](deploy/render.md#staging-results-for-pr-73) on 29 December 2026.
- [x] Confirm [teacher access to the Speaking Transcriber](docs/speaking-transcriber.md#current-teacher-workflow). The owner reported it working after deployment.
- [x] Show clip accuracy, fluency when available, assessed words and the count of review candidates. Distinguish Azure flags from low scores and provide timestamped playback with phoneme evidence when available.
- [x] Remove the per-recording cap. Keep the shared monthly budget and one Azure dispatch at a time. Reuse private results for the same recording and exact interval. Clear results at release.
- [x] Use Groq for optional practice suggestions from the measurements. Keep evidence available if Groq fails. Allow a text-only retry without another Azure call.
- [x] Let the teacher edit or dismiss a note and append it to Pronunciation. [PR #78](deploy/render.md#staging-results-for-pr-78) replaced temporary hiding with saved exclusions. Keep existing comments, teacher scores and explicit release.
- [ ] Check the live Azure result and Groq note on staging with a three-minute synthetic clip.
- [ ] Compare Azure usage before and after reopening the saved interval. Check mobile layout and latency on staging.

#### Step 23B.1d.1 — Automatic IELTS feedback refinement after pronunciation assessment

[Teacher workflow and limits](docs/azure-pronunciation.md#automatic-ielts-feedback-refinement) · Merged in [PR #74](https://github.com/nglphucvinh/english-teaching-platform/pull/74) at `c0a91a4`.

- [x] Return separate pronunciation and fluency suggestions from one Groq request. Cache both against the selected interval. Skip fluency when Azure supplies no fluency measurement.
- [x] Replace untouched Groq practice text and retain the original coherence advice without stacking pacing exercises. Leave lexical resource, grammar, answers, overall feedback and marks alone.
- [x] Protect teacher changes independently, including edits made during processing. Offer replacements for edited or untracked comments. Keep manual reviews manual.
- [x] Save per-criterion undo history in the private draft, invalidate review approvals on change and exclude history from the released report. Opening a saved clip never automatically reapplies feedback.
- [x] Run the local Chrome checks with simulated providers for manual reviews, automatic updates, concurrent teacher edits, undo after reload and saved-clip reuse.
- [x] Verify that release requires teacher review, omits unused suggestions and undo history, and deletes cached clip results in the same transaction.
- [x] Verify the [PR #74 API deployment](deploy/render.md#staging-results-for-pr-74) and both health endpoints. The startup timeout was resolved in PR #75.
- [x] Confirm the frontend and API both served `c0a91a4` after PR #74. Verify the refinement message in the public WebAssembly bundle and recheck both health endpoints.
- [x] Confirm that Groq automatically updates IELTS Speaking feedback after an Azure pronunciation assessment. The owner verified this on [Render staging after PR #75](deploy/render.md#staging-results-for-pr-75).
- [ ] Use synthetic speech on staging to check each criterion, teacher edits, undo and saved clips. Confirm the released student view contains only reviewed comments.

#### Step 23B.1d.2 — Speech runtime reliability

[PR #75](https://github.com/nglphucvinh/english-teaching-platform/pull/75) merged at `7c0690e` on 29 December 2026 · [Staging results](deploy/render.md#staging-results-for-pr-75) · [Local Debian rehearsal](PROJECT_STATUS.md#step-23b1d2-speech-runtime-reliability)

- [x] Allow 15 seconds per FFmpeg version and clip decode attempt. Retry each timeout once and bound the whole offline check to 70 seconds with a two-second termination grace period.
- [x] Distinguish timeout, missing Python, missing SDK, missing FFmpeg and invalid output. Stop a failed build. On failed startup disable Azure only for that process and preserve Groq and the local Praat option.
- [x] Rehearse a slow first attempt, exhausted retries, missing dependencies and explicit disablement on Debian 12 without sending audio to Azure.
- [x] Deploy the fix and confirm `Speech runtime OK` during build, startup and a subsequent startup. Verify both services run `7c0690e` and both health endpoints return HTTP 200.
- [x] Confirm live Azure pronunciation works on staging. The owner verified it after deployment.
- [ ] Verify local Praat fallback on staging before tutor validation.

#### Step 23B.1d.3 — Teacher review of pronunciation examples

[Teacher workflow](docs/azure-pronunciation.md#review-recognition-errors-before-sharing) · [Staging results](deploy/render.md#staging-results-for-pr-78) · [Project memory](PROJECT_STATUS.md#step-23b1d3-teacher-review-of-pronunciation-examples)

- [x] Merge [PR #78](https://github.com/nglphucvinh/english-teaching-platform/pull/78) at `18fdbd3` on 30 December 2026. Confirm [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/52704958727) passed.
- [x] Keep every replay candidate in playback order. Show 12 per page, preserve selections across pages and support **Exclude** and **Restore** per occurrence.
- [x] Keep automatic Groq feedback as the default. Offer review before generation and apply exclusions before selecting examples. Preserve teacher edits and original Azure measurements.
- [x] Save exclusions privately per interval with [migration 0034](backend/migrations/0034_pronunciation_review.sql). Reject stale choices, clear outdated suggestions and keep feedback retries independent of Azure. Show quota use before rechecking an older truncated result.
- [x] Verify locally with simulated providers, including 26 candidates over three pages, a 375 px viewport, repeated words, failed coaching, reopening and teacher edits.
- [x] Confirm both Render services live at `18fdbd3`, both offline speech checks, both health endpoints and the new controls in the deployed WebAssembly bundle.
- [x] Independently confirm migrations 0030–0034 on Neon staging as part of the [PR #80 migration check](deploy/render.md#staging-results-for-pr-80).
- [ ] Run the [staging word review checks](deploy/render.md#verify-pronunciation-word-review) with synthetic audio. Check saved choices, Groq regeneration, Azure usage, teacher edits and student visibility.

#### Groq pronunciation feedback reliability

- [x] Merge [PR #79](https://github.com/nglphucvinh/english-teaching-platform/pull/79) at `ded78b0` and confirm [both Render services and health endpoints](deploy/render.md#staging-results-for-pr-79). Include all review words, recurring pattern guidance, one bounded retry and independent validation.
- [x] Confirm [API diagnostics](deploy/render.md#diagnose-groq-pronunciation-feedback) with the owner's `RUST_LOG` setting. Two attempts failed with `invalid_fluency`. A manual retry succeeded. The rejected rule was unknown.
- [ ] Verify a synthetic exclusion across pages, preservation of the valid criterion during a retry and matching references in the browser and API logs. Confirm the retry uses no Azure seconds.

#### Groq feedback validation

- [x] Allow practice counts and durations, normalize whitespace and reject score and band references. Log [fixed reasons](deploy/render.md#validation-reasons-after-migration-0035) by field without logging learner or provider content.
- [x] Test targeted automatic and manual retries with simulated providers. Preserve valid comments across reopen, reset reasons when choices change and verify that retries spend no Azure quota.
- [x] Apply the [backend logging policy](deploy/render.md#backend-log-levels) in [PR #80](https://github.com/nglphucvinh/english-teaching-platform/pull/80). Keep busy and rate-limited calls at `WARN`, log recovery at `INFO` and escalate exhausted retries and credential failures to `ERROR`. Avoid duplicate HTTP alerts.
- [x] Merge [PR #80](https://github.com/nglphucvinh/english-teaching-platform/pull/80) at `a73c621` on 31 December 2026. Confirm [both Render services](deploy/render.md#staging-results-for-pr-80), speech runtime checks, health endpoints and frontend reason fields.
- [x] Verify all 34 Neon migration checksums through [0035](backend/migrations/0035_pronunciation_feedback_rejections.sql) and the private JSONB column with its empty default.
- [x] Record the owner's `RUST_LOG` update and confirm API startup `INFO` messages outside the coaching module.
- [ ] Verify coaching with synthetic speech. On the next validation failure, compare the browser reference with the API reason and severity. Check for `INFO` on recovery, `ERROR` on exhausted validation retries and `WARN` on rate limits.

#### Background speaking reviews and notifications

- [x] Support fractional end times, whole recordings, aligned controls and visible errors. [PR #88](https://github.com/nglphucvinh/english-teaching-platform/pull/88)
- [x] Show progress, elapsed time and a sticky indicator. Warn before leaving during submission. [PR #89](https://github.com/nglphucvinh/english-teaching-platform/pull/89)
- [x] Finish accepted checks in the background and reopen saved intervals without spending Azure quota again. [PR #90](https://github.com/nglphucvinh/english-teaching-platform/pull/90)
- [x] Notify the owner when a pronunciation check succeeds or fails. [PR #91](https://github.com/nglphucvinh/english-teaching-platform/pull/91)
- [x] Notify the owner when a Groq or OpenAI private preview succeeds or fails in Tools or a course. Keep the preview preference separate from pronunciation. [PR #92](https://github.com/nglphucvinh/english-teaching-platform/pull/92)
- [x] Record [local verification](PROJECT_STATUS.md#background-speaking-reviews-and-notifications) and [owner-confirmed staging deployments](deploy/render.md#staging-results-for-prs-88-to-92) on 31 December 2026.
- [ ] [Verify both notification categories on staging](deploy/render.md#verify-speaking-notifications-on-staging) with synthetic audio. Check navigation, saved results, privacy, read receipts, preferences and explicit retries.
- [x] [Verify staging Neon checksums for 0036–0039](deploy/render.md#staging-results-for-pr-94) against the repository. All matched on 1 January 2027.

#### Step 23B.1d.4 — AI-assisted overall feedback

- [x] Add [Suggest update](docs/speaking-transcriber.md#update-overall-feedback) to ready Groq previews in Tools and courses. Remind teachers when IELTS comments change, including after pronunciation refinement.
- [x] Send only the four saved comments. Enforce ownership, permission, enrollment, provider and revision checks. Reuse the current draft and Groq configuration.
- [x] Preview, retry, keep or accept suggestions. Preserve manual edits, discard stale replies and support one saved Undo. Keep private history out of student feedback.
- [x] Test both teacher workflows locally with simulated providers and synthetic audio, including narrow layouts, failed requests and reopening a saved draft.
- [x] Limit requests to 10 per review per UTC day. Test concurrent reservations, a second tab saving during generation and older editors saving without Undo metadata.
- [x] Merge [PR #94](https://github.com/nglphucvinh/english-teaching-platform/pull/94) at `dd4505d` and deploy to Render staging. [Confirm both health endpoints and the updated frontend](deploy/render.md#staging-results-for-pr-94).
- [x] Verify [migration 0040](backend/migrations/0040_overall_suggestion_budget.sql) on staging Neon. All 39 versions and checksums matched. Confirmed both budget columns, the zero default and the nonnegative constraint.
- [ ] [Exercise overall feedback on staging](deploy/render.md#verify-overall-feedback) in both Tools and a course. Record quality, latency and cost with live Groq before tutor validation.

#### Step 23B.1d.5a — Simple English for Groq feedback

- [x] Add an optional [A2 choice and local example](docs/speaking-transcriber.md#choose-the-feedback-style) to Tools and course Groq previews. Default to Standard English for each review.
- [x] Keep the style through preview retries, reopening, pronunciation coaching and overall suggestions. Preserve evidence, transcripts, scoring and teacher control.
- [x] Merge [PR #96](https://github.com/nglphucvinh/english-teaching-platform/pull/96) at `77fb081` and deploy to Render staging. [Confirm both health endpoints and the updated frontend](deploy/render.md#staging-results-for-pr-96).
- [x] Verify [migration 0041](backend/migrations/0041_speaking_feedback_style.sql) on staging Neon. All 40 versions and checksums matched. Confirmed the non-null Boolean, false default and validated Groq-only constraint on 1 January 2027.
- [ ] Exercise [both workflows on staging](deploy/render.md#verify-feedback-style) with synthetic speech. Check wording across saved previews, coaching and retries.

#### Step 23B.1d.5b — Change feedback style

- [x] Preview a [text-only rewrite](docs/speaking-transcriber.md#change-a-saved-draft) in either direction. Share the overall suggestion budget. Protect manual edits with explicit selection and one saved undo step.
- [x] Discard stale suggestions, reset approvals on apply and undo, retain Azure evidence and exclusions, and keep style and history private.
- [x] Test both directions, selective acceptance, manual edit protection and Undo after reopening with [simulated providers](PROJECT_STATUS.md#steps-23b1d5a-and-23b1d5b--feedback-style).
- [x] Confirm the deployed [rewrite preview, selective apply and Undo controls](deploy/render.md#staging-results-for-pr-96) in the frontend bundle.
- [ ] Test [selective rewrites on staging](deploy/render.md#verify-feedback-style). Check live Groq quality, privacy, latency and cost.

#### Steps 23B.1d.6a–6d — Feedback after transcript corrections

- [x] **23B.1d.6a** In both [Groq editors](docs/speaking-transcriber.md#update-feedback-after-correcting-a-transcript), track answer changes and offer an explicit suggestion, comparison, retry, keep, apply and private undo.
- [x] **23B.1d.6b** Preselect changed nonblank answers, allow other answers and compare one batch. Start with no proposed changes checked for application. Keep skipped feedback and reject stale suggestions.
- [x] **23B.1d.6c** Use the saved style across organization, lexical resource and grammar. Preserve pronunciation and pacing. Offer a separate goal based on the teacher's accepted comments.
- [x] **23B.1d.6d** Support direct edits, paste, original comparison, restore and undo in versioned private drafts. Reset approval and sharing after edits.
- [x] Confirm [PR #98 on Render staging](deploy/render.md#staging-results-for-pr-98) at `2dbbbf3` for both services. Check speech startup, API and database health, anonymous access and frontend bundle integrity. No migration required.
- [ ] Run the [transcript update walkthrough](deploy/render.md#verify-transcript-updates) in Tools and a course. Check live Groq wording, privacy, latency, cost and mobile usability.

#### Steps 23B.1d.7a–7d — Private speaking review folders

- [x] **23B.1d.7a** Add [private folders](docs/speaking-transcriber.md#organize-private-reviews), owner checks, counts, creation and renaming. Keep existing reviews in Ungrouped.
- [x] **23B.1d.7b** Support drag and drop, keyboard and touch Move, multi-selection and Undo across original locations. Reject partial moves and stale versions.
- [x] **23B.1d.7c** Confirm full folder counts and default to keeping reviews. Recheck changes and processing before permanent deletion. Revoke audio access and queue cleanup.
- [x] **23B.1d.7d** Search titles and folders, filter parts, sort by date or title and keep the selected view. Offer a folder picker and inline creation during upload.
- [x] Run private folder integration tests and Chrome walkthroughs with synthetic recordings and simulated providers, including keyboard cancellation, Undo and the narrow layout.
- [x] Resolve all three Sourcery findings. Require current placement versions for private deletion, protect synchronous pronunciation checks and accept unchanged placements in mixed moves.
- [x] Merge [PR #100](https://github.com/nglphucvinh/english-teaching-platform/pull/100) at `493b876` and deploy to Render staging. [Confirm main CI, both health endpoints, anonymous access checks and the frontend bundle](deploy/render.md#staging-results-for-pr-100).
- [x] Verify [migration 0042](backend/migrations/0042_private_speaking_folders.sql) on staging Neon. [All 41 versions and checksums matched](deploy/render.md#staging-results-for-pr-100) on 2 January 2027. Confirmed the review columns, ownership constraints, indexes and folder status view.
- [ ] Complete the [signed-in folder walkthrough](deploy/render.md#verify-private-review-folders) on desktop and a physical phone with synthetic reviews. Verify teacher isolation, deletion safeguards and R2 cleanup.

#### Steps 23B.1d.8a and 8b — Guided pronunciation review

- [x] **23B.1d.8a** Capture private [Whisper word timing](backend/migrations/0043_whisper_words.sql) and conservative alignment with Azure occurrences. Keep legacy reviews and homework usable without timings.
- [x] **23B.1d.8b** Show [Wording differs and All](docs/azure-pronunciation.md#compare-azure-and-whisper) in Tools and courses. Preserve all-page totals, stable occurrence choices and teacher edits.
- [x] Merge [PR #103](https://github.com/nglphucvinh/english-teaching-platform/pull/103) at `03d124d` and deploy to Render staging. [Confirm main CI, health, anonymous access checks and the frontend bundle](deploy/render.md#staging-results-for-pr-103).
- [x] Verify [migration 0043](backend/migrations/0043_whisper_words.sql) on staging Neon. [All 42 versions and checksums matched](deploy/render.md#staging-results-for-pr-103) on 2 January 2027. Confirmed the nullable column, validated privacy constraint and enabled cleanup trigger.
- [ ] Run the [signed-in walkthrough](deploy/render.md#verify-pronunciation-word-review) with synthetic speech. Check saved assessments, missing timing data, mobile replay and release privacy.

#### Step 23B.1d.8c — Private sound details

The [live SDK probe](docs/azure-pronunciation.md#live-sound-validation) returned five matches for all 326 sounds in three synthetic clips. Classroom validation remains open.

- [x] Merge [PR #105](https://github.com/nglphucvinh/english-teaching-platform/pull/105) at `6ab8b8a` with the [worker](backend/src/azure_speech.py) and [teacher controls](frontend/src/pronunciation/sounds.rs). Preserve contextual playback, word choices, teacher edits and the single-sound coaching field.
- [x] Deploy the API and frontend to Render staging. [Confirm main CI, public health, anonymous access checks and frontend asset integrity](deploy/render.md#staging-results-for-pr-105).
- [x] Verify [migration 0044](backend/migrations/0044_pronunciation_sound_details.sql) on staging Neon. [All 43 versions and checksums matched](deploy/render.md#staging-results-for-pr-105) on 2 January 2027. Confirmed the nullable JSONB column without a default and the validated `sound_details_match_cues` constraint.
- [ ] [Check both signed-in review paths](deploy/render.md#verify-pronunciation-sound-details) on desktop and a physical phone with synthetic speech. Verify wording differences, phrase replay, saved and older clips, quota reuse and student privacy.

#### Steps 23B.1d.9a–9e — Automatic Part 1 review

- [x] Limit [automatic review](docs/speaking-transcriber.md#automatic-part-1-review) to new Tools Part 1 Groq previews. Check the duration and offer immediate or deferred timestamps above three minutes.
- [x] Continue in the API after save, show progress and publish one private preview outcome per run.
- [x] Refine fluency and pronunciation, then write the overall goal from the saved criteria.
- [x] Reopen with recording and saved evidence, save transcript and word changes and regenerate while preserving teacher edits.
- [x] Exercise partial failure, duplicate submission, quota reuse and mobile-width review with local fixtures.
- [x] Merge [PR #107](https://github.com/nglphucvinh/english-teaching-platform/pull/107) at `8fcb21c`. Confirm lease renewal and reuse of validated suggestions after interrupted draft updates.
- [x] [Verify both Render services live on the merge commit](deploy/render.md#staging-results-for-pr-107), the API speech startup check, public health and authentication responses, frontend asset integrity and automatic selection in the signed-in form.
- [x] Verify [0045](backend/migrations/0045_part_one_review.sql) and [0046](backend/migrations/0046_part_one_suggestion.sql) on staging Neon. All 45 SQLx versions and checksums matched. Confirmed seven nullable columns, three validated checks and both updated views.
- [ ] [Run the full staging walkthrough](deploy/render.md#verify-automatic-part-1-review) with synthetic speech and live providers. Check the three-minute boundary, deferred selection, background completion, recovery, quota reuse and a physical phone.

**Follow-up phases**

- [ ] **23B.1e** Validate with the tutor and record quality, time saved and costs before deciding on classroom use.
  - [ ] Compare teacher-confirmed mishearings with wording differences. Record missed cases, false alarms and time to review the same clip using each view.
  - [ ] Compare student-written transcripts with recordings. Verify corrected recognition errors improve advice without hiding spoken errors.
  - [ ] Ask learners to explain the advice and try the practice goal. Check that simpler feedback preserves corrections, uncertainty and respectful tone.
  - [ ] Assess longer, spontaneous answers with the tutor using authorized samples. Check uncertain transcripts, mixed speakers, different accents and devices. Document how often proposed replay markers help or mislead the reviewer.

**Step 23C** · Keep automated pronunciation scoring and band estimates (F33 and F34) in a private validation pilot. The remaining simulator and formal assessment checks stay open.

### Step 24 — Diagnostics and weekly plans

**High**

- [ ] **F03** Save dated Reading, Listening, Writing and Speaking baselines. Mark missing or ungraded skills as pending. Let the tutor review results and adjust recommended priorities.
- [ ] **F04, F23** Build editable weekly milestones from the baseline, target, available time and optional exam date. Show progress and a countdown. Test absent, changed and past exam dates.
- [ ] **F31** Explain each rule-based recommendation using recent performance or a skill gap. Verify tutor overrides and useful suggestions when there is little history or AI is disabled.

### Step 25 — Mistakes and scheduled revision

**High**

- [ ] **F09** Collect released mistakes and teacher corrections in a private notebook. Show the student's response, explanation, permitted answers, feedback, retries and next review. Respect access changes and release rules.
- [ ] **F11, F12** Turn private vocabulary notes into flashcards with examples and pronunciation. Schedule vocabulary and mistake reviews based on recall. Verify successful and missed reviews change the next review date.
- [ ] **F13** Link recurring errors to targeted grammar exercises. Verify retries track improvement without rewriting the original result.

### Step 26 — Analytics, reports and portfolios

**Medium**

- [ ] **F16** Show trends by skill, date and target using comparable assessments. Flag insufficient data, keep practice estimates distinct from formal grades and show which tasks contributed to a trend.
- [ ] **F21** Export authorized PDF reports and CSV data. Check totals against the on-screen report and exclude private notes, unrelated students and unreleased feedback.
- [ ] **F22** Let students revisit essays, recordings, teacher feedback and revisions over time. Verify ownership, enrollment and retention rules for each item.

### Step 27 — Teacher productivity and reminders

**Medium**

- [ ] **F17, F18** Keep tutor notes and follow-up actions private. Prepare lesson objectives, agendas and pre-class tasks. Publish a separate student-facing summary without copying private notes.
- [ ] **F19, F25** Preview bulk assignment, scheduling and duplication actions. Copy selected lessons, assignments and assessments as independent drafts. Exclude enrollments, student work, feedback, notes and grades. Test retries and partial failures.
- [ ] **F20** Add configurable email and in-app reminders with quiet hours. Test time zones, opt-outs, repeated delivery, changed deadlines, cancellations and completed work.

### Step 28 — Optional AI assistance

**Medium**

The [approved transcriber sequence](#step-23a--speaking-transcriber) brings F26 and the speaking portion of F27 forward. Step 28 retains other AI assistance and spending controls.

- [x] **F26** Extend consent-based speaking transcripts to teacher recordings in [Step 23A](#step-23a--speaking-transcriber).
- [x] **F27 · Speaking** Deliver editable drafts and teacher approval before release in [Step 23B](#step-23b--speaking-feedback).
- [ ] **F28, F29, F30** Offer grammar, spelling and vocabulary help in practice. Let teachers generate draft questions from authorized materials. Require teacher approval before publication.
- [ ] Test consent, labeling, usage limits, spending controls, provider failure and a fully usable AI-off experience. Disable writing help in timed simulations and formal assessments. Preserve teacher grading authority.

F32 remains deferred. F33 and F34 are limited to the Step 23C validation pilot. F35 is excluded. See [AI scope](BRD.md#ai-scope) for the decision criteria.

### Step 29 — Future scope decision

**Future decision only**

- [ ] Assess learner demand, content rights, format, scoring and operating costs separately for TOEIC, TOEFL and other professional exams. Record a decision for each before adding support.
- [ ] Evaluate demand and costs for paid offerings separately. Record whether to proceed, defer or decline. Keep the free IELTS experience unchanged unless a new scope is approved.

## Deferred performance work

- [ ] Revisit [directory substring search](https://github.com/nglphucvinh/english-teaching-platform/pull/18#discussion_r4990911591) when directory size or measured latency warrants it. Preserve literal matching and pagination when evaluating indexes.
