# English Teaching Platform

Rust web platform for an IELTS tutor and adult students. Optional pronunciation tools use the Python Speech SDK and Praat WebAssembly.

## Current workspace

- `backend/` — Axum HTTP API.
- `feedback/` — shared IELTS practice scoring and text selection rules.
- `frontend/` — Leptos WebAssembly web interface.
- `docker-compose.yml` — PostgreSQL development service for OrbStack/Docker.
- `BRD.md` — business requirements.
- `requirement.md` — machine and development requirements.
- [Platform flowcharts](docs/flows/README.md) — trace account setup, classroom access, learning, feedback and staging requests.
- [Implementation checklist](checklist.md) — milestones, current work and acceptance tests.
- [Project memory](PROJECT_STATUS.md) — current decisions, implementation status and next steps.

## Pronunciation research

[PR #54](https://github.com/nglphucvinh/english-teaching-platform/pull/54) merged the [local comparison](tools/pronunciation/README.md) of OpenPronounce, Whisper Phoneme CTC and Praat. [PR #59](https://github.com/nglphucvinh/english-teaching-platform/pull/59) merged the [Step 23B.1b public Static Space pilot](tools/pronunciation/PILOT.md), which uses Praat WebAssembly to detect pauses in browser-generated tones. [Try Pause Lab](https://nglphucvinh-ielts-pause-lab.static.hf.space/) in a browser without signing in. Docker remains a separate fallback for the pilot.

Teachers can [review every flagged word](docs/azure-pronunciation.md#review-recognition-errors-before-sharing) and exclude recognition errors from [Groq feedback](deploy/render.md#staging-results-for-pr-80). Automatic coaching remains the default. Teachers can also review the words first. Azure checks only the selected clip, and Praat provides local pause timing when Azure is unavailable. See the [Render build and startup commands](deploy/render.md#optional-step-23b1c-pronunciation-checks).

## Staging and production deployment

Follow the [Render, Neon and Cloudflare R2 setup guide](deploy/render.md) and [Step 18 checklist](checklist.md#step-18--production-deployment). Start with staging in Singapore. The [Linux VM deployment](deploy/README.md) remains a disabled fallback. Local development still uses Trunk, the API on port 3000 and local material storage.

**[Open IELTS Classroom on staging](https://etp-web-staging.onrender.com)** to try the [teacher and student workspaces](#teacher-and-student-workspaces). Use a normal window for one role and a private window for the other. Follow the [two-account walkthrough](deploy/render.md#test-as-a-teacher-and-student) with synthetic data only. See the [speaking deployment record](deploy/render.md#staging-results-for-pr-96) and [remaining checks](checklist.md#step-23--ielts-simulator-and-practice). Production remains disabled.

**Hosting costs.** Staging uses the free Render and Neon plans. The [22 December staging test](deploy/render.md#staging-results-for-pr-40) measured a 51% smaller WebAssembly download with Brotli compression. Neon suspended with a signed-in teacher tab open. Reload older tabs once to pick up the new inbox behavior. The first request after an idle period can take longer.

## Run PostgreSQL

```bash
docker compose up -d postgres
```

The backend applies SQLx migrations automatically when it starts. Migrations are stored in `backend/migrations/`.

Outside development, supply `DATABASE_URL` and a new random `JWT_SECRET` of at least 32 bytes. Only `APP_ENV=development` enables cross-origin development requests, the default database URL and a temporary secret when unset.

Outside development, configure [private lesson storage](#private-lesson-storage) before starting the API.

The current schema includes users, teacher and student profiles, curriculum proposals, approved curricula, versioned teaching resources, courses, lessons, enrollments, assignments, calendar events, assessments, attendance and lesson progress.

## Run the backend

Start the backend from the repository root after PostgreSQL is ready. For local development, set `APP_ENV=development`; this allows the backend to generate a temporary JWT secret when `JWT_SECRET` is unset. The default database URL matches the PostgreSQL credentials in `docker-compose.yml`.

```bash
APP_ENV=development cargo run -p english-platform-backend
```

The [backend logging guide](deploy/render.md#backend-log-levels) covers provider calls, retries and failures. Set `RUST_LOG=english_platform_backend=info` to include all application modules. Filter for `ERROR` to find terminal failures. Rate limits and busy operations stay at `WARN`.

Keep this terminal open while using the frontend. Use `GET /api/live` for a process-only check (204, no database query). Use `GET /api/health` to verify PostgreSQL (200 or 503). On staging, keep the default Render TCP check and avoid external keep-alive requests. See [idle behavior](deploy/render.md#check-idle-usage).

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

## Administrator setup and accounts

Run this once from the repository root with the intended `DATABASE_URL`. In zsh, use a hidden prompt so the password stays out of your shell history and command arguments. Replace the sample email and name with the administrator's details.

```zsh
read -rs 'admin_password?Admin password (at least 8 characters) ' && {
  printf '\n'
  printf '%s\n' "$admin_password" | cargo run -p english-platform-backend -- bootstrap-admin admin@example.com "Platform Admin"
}
unset admin_password
```

The command applies migrations, creates the first administrator and exits. It refuses to replace an existing account or create a second administrator. Start the backend and frontend normally, then sign in with this account.

- Administrators can search by name or email, create students and teachers, edit their details, switch between those two roles and toggle access. Administrator accounts are read-only.
- Enable [teacher invitation emails](#teacher-invitation-emails) to let new teachers choose their own password.
- Saving an edit invalidates the user's existing sessions. A role switch keeps the previous profile and course history. Only the current role's profile is accessible.
- Students can register from the sign-in screen. Students and teachers can open **My profile** in their workspace.

| Endpoint | Access |
| --- | --- |
| `GET /api/admin/users?q=lee&after=0` | Admin search, up to 25 users per page. Pass the last ID as `after` when `has_more` is true. |
| `POST /api/admin/users` | Admin supplies `email`, `display_name` and `role`. Omit `password` for teachers when `teacher_invitations` is true in the directory response. All other accounts require it. |
| `POST /api/admin/users/{id}/invitation` | Admin sends the current `version` to replace an active teacher’s pending link. |
| `POST /api/auth/set-password` | A new teacher submits `token` and `password`. Success returns 204. Invalid, used and expired links return 400. |
| `PUT /api/admin/users/{id}` | Admin sends `email`, `display_name`, `role`, `is_active` and the current `version`. A stale version or duplicate email returns 409. |
| `GET /api/profile`, `PUT /api/profile` | Use the profile’s latest `version` from GET or a successful PUT when saving. A stale edit returns 409 and keeps the newer profile intact. |

The `account_audit` table records administrator creation and account changes in the same transaction as each write. It stores actor and target IDs, role and status changes, name and email change flags, and timestamps.

### Teacher invitation emails

On [staging](https://etp-web-staging.onrender.com), new teacher invitations use `noreply@mail.ourenglishdesk.fyi`. Resend verified the domain, and a test invitation reached a mailbox other than the Resend account email. The password setup link opens the Render frontend. See the [staging DNS and sender settings](deploy/render.md#teacher-invitation-email).

To enable automatic invitations in another environment, [verify a sending domain in Resend](https://resend.com/docs/dashboard/domains/introduction) and leave click tracking off for password links. Configure these three values on the **backend only** (the Render web service, the VM environment file or a local `.env`), then restart the API. Deploy the updated frontend alongside the API. Migration 0021 runs at backend startup.

| Setting | Value |
| --- | --- |
| `RESEND_API_KEY` | A Resend sending key stored as a secret |
| `EMAIL_FROM` | A plain address on the verified domain, such as `teachers@example.com` |
| `APP_PUBLIC_URL` | The frontend origin, such as `https://learn.example.com`. Local development also accepts `http://localhost:8080`. |

Leave all three empty to keep manual password creation. Partial configuration prevents startup. Student registration and existing accounts are unchanged.

#### Invite a teacher

1. In **User accounts → New account**, enter the teacher’s name and email, select **Teacher**, then choose **Create and email teacher**.
2. The directory shows **Awaiting password setup**. The email contains a **Set your password** button and a plain-text link. The link works once and expires after 24 hours. Keep it out of logs and support messages.
3. The teacher opens the link, enters and confirms a password, then signs in with the invited email address. Refresh the directory to see the updated account.

#### If the email doesn’t arrive

The account is saved before the email request. The creation response includes `invitation_sent`, which reports whether [Resend accepted the message](https://resend.com/docs/api-reference/emails/send-email). Check the address and spam folder, then use **Directory → Resend link** on the existing account. Each resend or account edit invalidates the previous link. After correcting an address, save the edit and resend. Only active teachers awaiting setup can receive a new link. A pending teacher must finish setup before switching roles.

#### Verify delivery on staging

1. Invite a new teacher using a mailbox you control that differs from the Resend account email. Confirm the message arrives from `noreply@mail.ourenglishdesk.fyi`.
2. Choose **Resend link** before setting a password. Open the first link in a signed-out browser. The form may still appear. Confirm that submitting it fails.
3. Open the newest link on `https://etp-web-staging.onrender.com`, set a password and sign in as the teacher. Sign out and try both links again. Neither should change the password. Confirm that the saved password still works.

The [staging results](deploy/render.md#teacher-invitation-email) cover two separate checks. A second mailbox confirmed delivery. A synthetic teacher using a Resend test address verified resend, single use and sign-in. The automated tests use a local email server.

### Recover an administrator password

Only a database operator with owner privileges on `app_users` can run recovery. Apply migrations through 0008 first. Set `ADMIN_RECOVERY_DATABASE_URL` in the operator shell to the intended database using a protected credential source. Keep it out of the web service environment. Recovery has no HTTP endpoint and does not fall back to `DATABASE_URL`.

Use zsh and substitute the existing administrator's email. Supply the new password through the hidden prompt.

```zsh
read -rs 'new_password?New admin password (at least 8 characters) ' && {
  printf '\n'
  printf '%s\n' "$new_password" | cargo run -p english-platform-backend -- reset-admin-password admin@example.com
}
unset new_password ADMIN_RECOVERY_DATABASE_URL
```

The command only updates an active administrator. It revokes prior sessions and records the database role and target account in `account_audit` in the same transaction. Verify a fresh sign-in and the `admin_password_reset` audit entry.

### Deploy account management

1. Back up PostgreSQL. Put the service into maintenance mode and stop routing requests to every old API instance. Drain in-flight requests, then stop those instances and prevent them from restarting. Older releases ignore session versions and can accept revoked tokens after reactivation.
2. Start one updated instance behind the maintenance page to apply migrations 0007 and 0008. Verify both migrations completed and `/api/health` reports a healthy database.
3. Deploy the same backend revision and signing secret to every instance. Deploy the matching frontend, which supplies profile versions. Invalidate cached frontend entry points and reload open tabs.
4. Verify every traffic target runs the new revision before allowing account edits or password resets. Test with a disposable account. After deactivation and reactivation the original token must still return 401 from `/api/auth/me`, and a new login must succeed.
5. Restore traffic. For rollback, drain the fleet again and use a release that enforces session versions. Keep traffic offline if only an older release is available. Reverting code alone does not undo account changes or preserve revocation on legacy instances.

## Tests

The account and course integration tests use SQLx to create isolated databases. Use a local development PostgreSQL role with database creation privileges. With the Compose service running, run the following from the repository root.

```bash
DATABASE_URL=postgres://english_platform:english_platform_dev@localhost:5432/english_platform cargo test --workspace
```

## Teacher and student workspaces

After sign-in, **Courses** shows **Course library** for teachers and **My courses** for students. Search by title or filter by status when you have multiple courses. Select a title to open **Lessons**, or use a shortcut on the course card. **All courses** returns to the library. Select your initials to edit your profile.

| To do this | Choose |
| --- | --- |
| Start a class as a teacher | **Courses → New course** for a blank draft or **Resources → Curricula → Published curricula** for a template |
| Reuse a question or teaching material | [Resources → Question bank or Materials](#teaching-resources) |
| Enroll a student as a teacher | Open a draft or active course and choose **Students → Enroll student** |
| Find homework, assessments or progress | Open an active course and choose **Assignments**, **Assessments** or **Progress** |
| Practise Reading or Writing | Open an active course and choose [Practice](#ielts-simulator-and-practice) |
| Assess a recording privately without a course or student | [Tools → Speaking Assessment](docs/speaking-transcriber.md#private-assessments-in-tools) |
| Review a recording from class | [Grading → Speaking transcriber](#speaking-transcriber) |
| Review submissions across classes | **Grading** in the teacher navigation |
| Read messages or check the schedule | **Inbox → Messages** or **Calendar** in the main navigation |

- **Today’s schedule** shows teachers the current local day. **Upcoming lessons** shows students ongoing and upcoming events over the next seven calendar days. Choose an event to open that day in **Calendar**.
- **Recent activity** previews the first three notifications from **Inbox**, with unread items first.
- **Assignments** prioritizes unsubmitted work and corrections for students, and pending submissions for teachers. The badge counts outstanding tasks for students and submissions awaiting review for teachers.

**Protect unfinished work.** Switching sections in the same course keeps forms open in memory. Editing the course title or description also preserves an unfinished assignment. Save or submit before changing courses, changing course status, reloading or signing out. Leaving **Assignments** stops an active speaking recording.

### Personalized dashboards and centralized grading

**Students** can open an item in **Your work** to resume an assessment, submit homework or make a correction. A running timed assessment comes first, followed by homework in deadline order and other open assessments. Overdue work stays visible until submitted. **Recent feedback** previews the five most recent teacher returns. Select one to open the full review and history.

**Teachers** can start with the oldest submission in **Teaching today** or open **Grading** to filter by class, student, skill and local submission date. Choose a skill when assigning homework. Speaking recordings use Speaking automatically. Existing untagged assignments use Homework completion. A mixed assessment matches each of its skills and counts once. Fully auto-scored papers remain accessible in **Assessments**. **Follow up** lists missing overdue homework and outstanding correction requests separately.

1. Select a submission to open the course review. **Load recording** plays speaking homework. Corrections include the learner’s earlier attempts.
2. Expand **Saved comments** to save a reusable comment of up to 500 characters. **Insert** appends it to your private feedback draft. Review the wording before returning the work.
3. Choose **Return feedback** or **Return grade** to release feedback. A requested correction re-enters the queue when the student submits it. **Next submission** follows the filtered queue. **Back to grading queue** keeps the filters. Use **Refresh** to see changes made in other sessions.

The backend applies `0023_grading.sql` at startup. Upgrade the API before the frontend. The authenticated `GET /api/student/dashboard` and `GET /api/teacher/dashboard` routes derive access from the current account. Teachers can add and remove their own comments with `POST /api/teacher/comments` and `DELETE /api/teacher/comments/{id}`. Students never receive the comment library or private drafts.

## Teacher course API

The teacher course-management API requires a bearer token for a user with the `teacher` role:

```text
GET   /api/teacher/courses
POST  /api/teacher/courses
PATCH /api/teacher/courses/{course_id}
```

Sign in as a teacher and select **New course** to create a draft. Open it from **Course library** to manage it. Teachers can edit their own drafts and active courses. Activating a draft grants access to students who already have an active enrollment. Archiving a draft, active or completed course hides it from students and preserves its lessons and enrollments. Archived courses remain read-only in the teacher library.

Migration 0009 adds a course `version` starting at zero. Send the version from the latest teacher response with each PATCH. For example, these requests edit, activate and then archive a new draft in sequence.

```json
{"action":"edit","version":0,"fields":{"title":"IELTS Speaking","description":"Weekly interviews","target_band":"7.5","duration_months":16}}
```

```json
{"action":"activate","version":1}
```

```json
{"action":"archive","version":2}
```

Editing replaces all four course fields. Use `null` for an unset target band or duration. A stale version, invalid transition or duplicate course title for the same teacher returns 409. A missing course or a course owned by a different teacher returns 404. Course writes and student detail reads limit lock waits to two seconds and individual statements to five seconds. If the database times out, the API returns 503. Retry after a short delay.

Students can open published lessons in active or completed courses with an active enrollment. Drafts and archived courses are excluded from the student list and return 404 on direct access.

Student course API:

```text
GET /api/student/courses
GET /api/student/courses/:course_id
```

## Teaching resources

Step 22 is [live on staging](deploy/render.md#staging-results-for-pr-49). Teachers open **Resources** for the **Question bank**, **Materials** and **Curricula**.

### Create and find items

1. Choose **New question** or **New resource**. Enter a title, topic and level. Optional tags help you find related work later.
2. For a question, choose the skill, scoring method and points. Enter the prompt and either the answer key or a student-facing rubric. Use **Private teacher notes** for explanations and marking instructions. Students never receive those notes or the answer key.
3. For a resource, choose a document, passage, model answer, audio, image, video or link. Documents, passages and models accept up to 20,000 characters of text, an HTTPS link or both. Other types require an HTTPS link. Use stable URLs without credentials, private tokens or student data. For private PDF and slide uploads, use [lesson materials](#lessons-and-materials).
4. Credit the source and select original or licensed work. Record reuse conditions for licensed items. Students can see attribution on attached materials. The licence notes stay private. Include any required question attribution in the prompt.
5. Choose **Save draft** to keep an item private or select **Publish this version for reuse** and choose **Publish version**. Only the owner can search, preview and edit their library. Publication makes the current version selectable in course editors. Students gain access when the teacher publishes the paper or lesson.

Search by title, tags, source, prompt or resource text. Combine filters for type, level, topic, status and question skill. Open a result to preview it. Use **Previous version** and **Next version** to inspect saved revisions. **Edit version** starts from the latest revision. Each save adds a version. Saving a new draft withdraws the item from the picker and keeps previous course copies intact.

### Reuse and release

- **Assessment** In a new or draft paper, choose **Add from question bank**, preview a result and select **Copy question**. An untouched first question is replaced. Further copies are appended. You can edit the copy independently. Save and [publish the assessment](#assessments-and-grades). Changes to the bank leave the paper, its scoring rules and previous results intact.
- **Lesson** On a draft lesson, choose **Attach from library**, preview a result and select **Attach resource**. Publish the lesson to share that version with enrolled students. To replace it, return the lesson to draft, remove the old resource, attach the new version and republish. An external link preserves the saved URL. The external host controls the content behind it and access to it.

### Library API and rollout

Deploy the API and verify `0025_teaching_library.sql` before updating the frontend. Include the new tables in PostgreSQL backups. All library requests require the owning teacher's session.

| Endpoint | Behavior |
| --- | --- |
| `GET /api/teacher/library?kind=question` | Use `question` or `resource`. Filter with `query`, `skill`, `format`, `topic`, `level` and `published`. Display 20 summaries at a time. A 21st row signals more results. Pass the last displayed ID as `before`. |
| `GET /api/teacher/library/{id}` | Read current content or use `?version=1` for a specific revision. |
| `POST /api/teacher/library` | Send a unique `Idempotency-Key`, `version: 0`, `published` and `content`. Identical retries return the original ID. |
| `PUT /api/teacher/library/{id}` | Send the current version, publication choice and replacement content. A stale version returns 409. |
| `PATCH /api/teacher/courses/{course}/lessons/{lesson}` | Send `action` of `attach` or `detach`, the current lesson `version` and library `item` ID. Attach also requires the published `revision`. |

Content includes `title`, `topic`, `level`, optional `tags`, `source`, `rights` (`original` or `licensed`) and `license` for licensed work. Include one [assessment question](#assessment-api-and-rollout) under `question` with optional `explanation` and `marking_notes`, or a `resource` containing `kind`, `text` and `url`. Use `model` for model answers.

## Curriculum proposals

1. In the teacher workspace, choose **Resources → Curricula → New proposal**. Enter the course overview, learning objectives and duration in whole months. Add lessons in teaching order and submit the plan.
2. In the admin workspace, choose **Review proposals** and expand the submission. Enter feedback to request a revision. The teacher can open the returned plan, edit it and resubmit. Use **Refresh list** to see changes made in another session.
3. Choose **Approve curriculum** to save a snapshot. Reopen the approved item and choose **Publish curriculum** to share it with all teachers. Review notes stay private to the author and administrators.
4. Under **Published curricula**, a teacher can name a new course and choose **Create draft from curriculum**. This copies the overview and objectives into the course description and creates ordered draft lessons. Edit, enroll and publish through the existing course tools. Changes to a class leave the template and other classes intact.

Migration `0013_curriculum_review.sql` runs at API startup. Deploy the backend before the frontend. It adds proposal versions, a review history with the submitted plan for each decision, and publication details on the approved snapshot. Existing courses and lessons stay unchanged. Older proposals without a compatible lesson plan require a revision before approval. The original data stays in the review history.

| Authenticated endpoint | Purpose |
| --- | --- |
| `GET /api/curriculum-workspace` | Teachers see their proposals and the published library. Administrators see all proposals. |
| `POST /api/teacher/proposals` | Submit the fields below with a unique `Idempotency-Key` header (1–128 letters, digits or hyphens). Reuse that key when retrying the same submission. |
| `PUT /api/teacher/proposals/{id}` | Resubmit a returned proposal with its current `version` and replacement `fields`. |
| `PATCH /api/admin/proposals/{id}` | Send `{"action":"request_revision","version":0,"notes":"Add a mock exam"}` or `{"action":"approve","version":0}`. |
| `POST /api/admin/curricula/{id}/publish` | Publish once, using the `curriculum_id` from the approved proposal. |
| `POST /api/teacher/curricula/{id}/courses` | Send a unique course title such as `{"title":"IELTS evening cohort"}`. |

Example submission with one lesson

```json
{
  "title": "IELTS writing",
  "description": "Academic writing workshops",
  "duration_months": 1,
  "plan": {
    "objectives": "Write a clear argument",
    "lessons": [
      {"title": "Essay structure", "objectives": "Organize ideas", "instructions": "Outline a response."}
    ]
  }
}
```

Each proposal needs 1–200 lessons. Titles are limited to 200 characters, overview, objectives and feedback to 4,000 characters each, and lesson instructions to 20,000 characters. Keep the JSON request within 2 MiB. A stale version, invalid transition or duplicate course title returns 409. Refresh before retrying a review.

## Student enrollment

Teachers choose **Students** on a course card or inside the course. Administrators open **Student enrollment → Manage courses** and choose a course by title and teacher email. Enter the exact email address of an active student account and select **Enroll student**. Select **Remove** and confirm to revoke access. Use **Refresh roster** to see changes made by someone else.

You can enroll students in drafts and active courses. Drafts become visible to enrolled students on activation. Completed courses allow removals only. Archived courses are excluded from roster management. Removing a student cancels the enrollment and blocks further course and lesson requests, including requests within an existing session. Refresh an open student workspace to update the library.

```text
GET    /api/admin/courses
GET    /api/courses/{course_id}/enrollments
POST   /api/courses/{course_id}/enrollments
DELETE /api/courses/{course_id}/enrollments/{student_id}?version={version}
```

Only admins can list courses across teachers. Roster requests require a bearer token for an admin or the course owner with the teacher role. POST accepts `{"email":"student@example.com"}`. Each successful roster request returns the course status and all non-cancelled enrollments with enrollment status, student ID, name, email, account eligibility and enrollment version. Use the returned version for removal. A missing or ineligible student account returns 422. A duplicate enrollment, stale removal or disallowed course state returns 409.

Paused and completed enrollments appear on the roster but do not grant access. To restore access on an active course, remove the old enrollment first, then enroll the student again.

Migration 0010 runs at API startup. Each change records the actor, action, enrollment and version in `enrollment_audit`. Re-enrolling a removed student reuses the cancelled record and advances its version so an older removal request cannot revoke the new enrollment.

## Lessons and materials

Teachers select the course title to open **Lessons**. Choose **New lesson**, enter a title, objectives and instructions, then select **Create draft lesson**. Teachers can reorder adjacent lessons and attach PPTX or PDF files up to 200 MiB each. Check each attachment before choosing **Publish lesson**. The student receives the complete original, including any slide notes and embedded media. Keep teacher notes and answer keys separate or share a student-safe PDF. Use **Return to draft** to hide a lesson before editing or removing files. Completed and archived courses are read-only.

Enrolled students open a course to see its published lessons in order. Selecting a filename downloads the original for use in a compatible viewer. The API checks authorization on every download. Removing enrollment, returning a lesson to draft or archiving the course blocks new student requests. Downloads already authorized can finish and students can retain local copies.

```text
GET    /api/teacher/courses/{course}/lessons
POST   /api/teacher/courses/{course}/lessons
PATCH  /api/teacher/courses/{course}/lessons/{lesson}
POST   /api/teacher/courses/{course}/lessons/{lesson}/materials?version=0
DELETE /api/teacher/courses/{course}/lessons/{lesson}/materials/{id}?version=1
GET    /api/materials/{id}
```

All requests require bearer authentication. To create a draft, send a unique `Idempotency-Key` header (1–128 letters, digits or hyphens) and reuse it on retries. An example body is `{"title":"Reading","objectives":"Find the main idea","instructions":"Open the slides."}`. PATCH accepts `{"action":"edit","version":0,"fields":{"title":"Reading practice","objectives":"","instructions":""}}`, `{"action":"move","version":1,"neighbor":42}` or `{"action":"publish","version":2}`. Use `unpublish` to return to draft. Upload raw file bytes and pass the percent-encoded UTF-8 filename in the `X-Material-Name` request header. Use the latest lesson version returned in the teacher list after each change. Stale edits, invalid transitions and duplicate attachment names return 409. Oversized files return 413 and unsupported files return 415.

### Private lesson storage

With migration 0020 and `MATERIALS_DIRECT_UPLOADS=true`, teachers can [upload lesson files directly to R2](deploy/README.md#direct-lesson-upload). The frontend calls `POST /api/teacher/courses/{course}/lessons/{lesson}/uploads` with `filename`, `size` and `version`. A null result selects the original authenticated upload route. Otherwise PUT each part to its signed URL and POST the returned `key` and ordered `etags` to `/uploads/complete` under that lesson. The local filesystem remains the default in development. To exercise direct uploads locally, run `bash deploy/test-storage.sh` with Docker, curl and the test `DATABASE_URL` configured.

Migration 0011 adds lesson instructions, versions and attachment metadata. Migration 0012 adds creation keys and a persistent cleanup queue. PostgreSQL stores the lesson reference, original filename, byte count, creation time and an opaque object key. The API streams downloads from private storage. The browser uses a temporary local blob URL and needs enough space for the full download.

- **Development** defaults to the Git-ignored `.materials/` directory relative to the API working directory. Start from the repository root. Use an absolute `MATERIALS_DIR` for a persistent private volume outside any web root.
- **Production** requires either `MATERIALS_DIR` or `MATERIALS_BUCKET`. Prefer a private S3 bucket with public access blocked. Set `MATERIALS_BUCKET` to the bucket name and `AWS_REGION` to its region. For compatible providers, set `AWS_ENDPOINT` to the provider’s HTTPS endpoint. Supply credentials to the API only, preferably through a workload role. Grant access to read, write and delete under `lessons/`, including multipart upload and abort permissions. Configure cleanup of incomplete multipart uploads.
- **Rollout** requires the same storage configuration on every API replica. Copy existing objects with keys intact before switching stores. Deploy the API before the frontend. Verify a test upload, download and removal with the production provider. Back up the database and objects together and test restoring both. Check storage logs and reconcile unreferenced objects after interrupted operations before deleting anything.
- **Capacity** should allow 200 MiB request bodies and up to 15 minutes to receive them. Each API process accepts two uploads at once, stages them in temporary files and writes large objects in 8 MiB parts. Reserve at least 400 MiB of temporary space per process plus overhead. Allow the two custom headers through the proxy and redact sensitive headers from logs. The API times out idle body reads after 30 seconds. Single-part storage writes time out after 30 seconds and multipart transfers after five minutes.
- **Quota and cleanup.** Each course can hold up to 200 files totaling 2 GiB, including reserved space and queued deletions. The API returns 507 when the course is full. The worker scans on startup, then waits for the next deadline or a local queue change. An empty queue gets a fallback check every six hours while the API runs. Removal blocks new access immediately and gives already authorized requests five minutes to open the file. Uncommitted uploads become eligible for cleanup after 15 minutes. The worker retries failed deletions after five minutes. Monitor `material_cleanup` for persistent failures and retain a bucket policy to expire incomplete multipart uploads.
- **Validation** checks filenames, size, the PDF header or PowerPoint package entries, and rejects the standard VBA project entry. This is a format check only. Before accepting untrusted uploads, add a malware scanner and quarantine files until they pass. See the [OWASP upload guidance](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html) and [S3 multipart guide](https://docs.aws.amazon.com/AmazonS3/latest/userguide/mpuoverview.html).

## Assignments and feedback

1. In **Course library**, open an active course and choose **Assignments → New assignment**. Select the whole class or one enrolled student. Add instructions, a future deadline and an optional resource. **Assign work** shares it immediately.
2. Students choose **Assignments** on the course card and expand an assignment. Times display in the browser’s local time zone. The course shows reminders within 24 hours of a deadline and flags overdue work. Late submissions remain open and receive a late label.
3. Submit text, one file, or both. Use **Refresh assignments** to see work from another session. Wait for **Last saved** before leaving an unfinished [text draft](#autosave-and-recovery). Reattach files and recordings after reopening. Wait for **Work submitted** to confirm final submission.
4. Teachers open the assignment to read pending submissions, add written feedback and optionally give a whole-number score from 0 to 100. Select **Request correction** before returning feedback to unlock one additional attempt. Each review is final for that attempt. Earlier work and scores stay visible.

Class assignments follow the active roster, including later enrollments. Individual assignments stay private to the recipient and course teacher. Removing enrollment immediately blocks student access to work and files. Re-enrollment restores the student's history. Completed courses are read-only. Draft and archived courses do not expose assignments.

### Assignment API

All paths below start with `/api/courses/{course_id}` and require bearer authentication.

| Endpoint | Request or response |
| --- | --- |
| `GET /assignments` | Lists visible assignments in deadline order, with pending review counts for teachers or the student's latest status. |
| `POST /assignments` | Teacher sends `title`, `instructions`, `due_at` (Unix seconds), optional `student_id` and optional `resource_id`. Omit the student ID for the whole class. Use a unique `Idempotency-Key` header and reuse it for an identical retry. |
| `GET /assignments/{id}/attempts` | Returns the teacher's review queue and history, or just the signed-in student's attempts. |
| `POST /assignments/{id}/attempts` | Student sends `attempt` starting at 1 with `answer` and/or `file_id`. Retry with the same attempt number and payload. Advance by one only after a correction request. |
| `PATCH /assignments/{id}/attempts/{attempt_id}` | Teacher sends `feedback`, optional `score` and `revision_requested`. Use the attempt's database ID, distinct from its sequence number. |
| `POST /assignment-files` | Upload raw bytes with a percent-encoded filename in `X-Material-Name` and a unique `Idempotency-Key`. Reuse this key only for the same file and destination. Students must include `?assignment_id={id}`. Use the returned ID as the resource or submission file. |
| `GET /assignment-files/{file_id}` | Downloads a linked file after checking course, recipient and submission access. |

### Assignment deployment

Migration `0014_assignments.sql` runs at API startup. Upgrade all API replicas before enabling the new frontend so uploads share the same quota accounting. Use the [private storage configuration](#private-lesson-storage) for both the `lessons/` and `assignments/` prefixes. Include both in backups.

Assignments accept one PDF, PPTX, DOCX, JPEG, PNG, WAV, MP3 or MP4 per assignment or attempt, up to 200 MiB. The existing 2 GiB and 200-file course limits include lessons, assignment files and pending uploads. A student can use up to 400 MiB and 40 files per course. Unlinked uploads expire after an hour. The file checks inspect headers and Office package entries only. Add malware scanning and quarantine before accepting untrusted production uploads.

## Speaking Transcriber

For an ad-hoc review, open **Tools → Speaking Assessment** and select Part 1, 2 or 3. [Private assessments](docs/speaking-transcriber.md#private-assessments-in-tools) belong to the teacher and have no course, student or release step. The teacher can reopen, edit and delete them from **Private review history**. Writing Assessment is coming soon.

For [new Tools Part 1 Groq previews](docs/speaking-transcriber.md#automatic-part-1-review), **Save private preview** starts transcription, Azure assessment and feedback updates. Above three minutes, select learner timestamps before or after saving. Check the transcript and pronunciation examples, then regenerate only if needed. Other reviews retain the separate check described below.

For a course review, open **Grading → Speaking transcriber**, choose the course and select **Open transcriber**. You can also open **Courses → your course → Speaking**. New teacher uploads support private previews when a provider is configured. Manual review remains available.

1. Choose **New speaking review**, an enrolled student, a title and Part 1, 2, 3 or Full mock. Enter up to 30 questions or cues, one per line. Upload the recording and check the selected student. The student and exercise are fixed on save.
2. With Groq configured, **Groq · Private preview** is selected by default. New reviews rely on the platform agreement for audio processing. Choose **Save private preview**. Processing starts immediately. You can leave and use the [private preview notification](docs/speaking-transcriber.md#private-preview-notifications) to reopen the review.
3. Listen and correct the transcript and notes under each question. Use **Load recording → Mark current time** to set a playback point. Check and edit the overall practice goal and the four comments on fluency and coherence, lexical resource, grammatical range and accuracy, and pronunciation. Check the audio especially carefully for unclear words, pauses and speaker changes.
4. Optionally enter all four scores in the [Speaking rubric](#how-practice-estimates-work) and approve a practice estimate. For a short sample, give feedback alone. Choose separately whether to share the transcript. The teacher sets all scores.
5. Wait for **Last saved** and confirm you checked the generated draft against the recording. Edits or a reload require a fresh check. **Preview feedback** shows the student copy. **Return feedback** is final, clears private drafts and leaves course grades unchanged. The student can replay the recording and read the reviewed feedback under **Speaking**.

In **Tools → Speaking Assessment → Private review history**, [organize reviews by folder](docs/speaking-transcriber.md#organize-private-reviews) or leave them ungrouped. Use **Move** or drag the grip. Folder deletion keeps the reviews by default. For a single private review use **More review actions (•••) → Delete**. [PR #100 is deployed on Render staging](deploy/render.md#staging-results-for-pr-100). Reload older tabs before managing folders or deleting reviews.

To [delete a course review](docs/speaking-transcriber.md#deleting-a-review), choose **Delete** beside **Open review**, check the student and exercise, then confirm with the red **Delete** button. Student access ends immediately. [R2 cleanup](deploy/render.md#staging-results-for-pr-84) starts after a five-minute grace period.

For a [separate pronunciation assessment](docs/azure-pronunciation.md#detailed-assessment), choose **Load recording** and expand **Pronunciation · Private listening checks**. Select 1–180 seconds of learner speech. To check recognition before coaching, tick **Review words before sending examples to Groq** before choosing **Check with Azure**. Otherwise, eligible Groq reviews update untouched comments automatically if the editor stays open.

After **You can leave now** appears, you can close the tab. Check progress in review history or open **Inbox → Notifications** when you return. Reopen the review and choose **View saved assessment** to see the result and any suggested comments without changing your draft or spending Azure quota again.

When [**Wording differs**](docs/azure-pronunciation.md#compare-azure-and-whisper) appears, replay the phrase and compare Azure with the original Whisper wording. Open **All** for every candidate. Expand a word and open [**Sound details**](docs/azure-pronunciation.md#inspect-sound-details) when available. Choose an IPA symbol to see which sounds Azure ranked highest. Replay the phrase to judge clarity. Use **Next** and **Previous** to review 12 occurrences per page. Choose **Exclude** on a misheard occurrence or **Restore** to undo that choice. **Generate Groq feedback** or **Update Groq feedback** saves the choices across all pages. Without Groq, use **Save word choices**. Check the [updated comments](docs/azure-pronunciation.md#automatic-ielts-feedback-refinement) under **IELTS Speaking feedback**. In manual reviews, edit the practice note and choose **Add to Pronunciation**.

Groq considers every included replay example and can highlight recurring patterns. If one comment fails, [retry the missing feedback](docs/azure-pronunciation.md#if-groq-feedback-is-missing) and keep the valid suggestion. **View saved assessment** and feedback updates use no additional Azure quota. If an [older assessment](docs/azure-pronunciation.md#review-recognition-errors-before-sharing) only saved 12 examples, **Recheck with Azure for all words** uses the displayed quota and replaces that assessment and its exclusions on success.

Older pending requests still wait for the student's response. Changing the workflow does not automatically send old recordings.

For older [Step 23A reviews](deploy/render.md#staging-results-for-pr-51), permission covers transcription alone. After student opt-in, use **Generate draft** with the original provider, select a passage and choose **Copy to question**.

**Manual review** works with both providers disabled. If processing fails, use **Check status**, **Retry preview** or **Continue manually**. Switching to manual work discards late results. Reopening or repeating a save reuses the same review. Explicit retries may incur another charge.

### Transcriber API and deployment

[Teacher Tools is live on Render staging](deploy/render.md#staging-results-for-pr-86) and requires [migration 0036](backend/migrations/0036_teacher_tools.sql). Private folders require [migration 0042](backend/migrations/0042_private_speaking_folders.sql). Deploy the API before the matching frontend. [PR #103 deployed guided pronunciation review on Render staging](deploy/render.md#staging-results-for-pr-103). [PR #105 added private sound details](deploy/render.md#staging-results-for-pr-105). [PR #107 deployed automatic Part 1 review](deploy/render.md#staging-results-for-pr-107) with migrations [0045](backend/migrations/0045_part_one_review.sql) and [0046](backend/migrations/0046_part_one_suggestion.sql). All 45 SQLx versions and checksums matched on staging Neon. [Verify live Part 1 processing](deploy/render.md#verify-automatic-part-1-review) with synthetic speech. The signed-in [word and sound review](deploy/render.md#verify-pronunciation-sound-details) and [folder](deploy/render.md#verify-private-review-folders) walkthroughs remain open.

The private endpoints under `/api/tools` reuse the transcriber, audio uploads and draft editor. Each teacher has a separate allowance of 200 files and 2 GiB, including pending uploads and recordings awaiting cleanup. Course storage quotas are unchanged.

[Migration 0035](backend/migrations/0035_pronunciation_feedback_rejections.sql) added the feedback validation reasons used in [browser diagnostics](deploy/render.md#validation-reasons-after-migration-0035). Groq feedback can include practice instructions such as “Repeat 3 times”. If a comment fails validation, the retry asks Groq to correct that field and keeps any valid comment. The [pronunciation endpoints and runtime](docs/azure-pronunciation.md#api-and-privacy) are independent of the [preview provider](backend/migrations/0029_speaking_provider.sql). This includes [teacher reviews](backend/migrations/0027_speaking_reviews.sql) and [preview jobs](backend/migrations/0028_speaking_previews.sql). Configure secrets on the backend only. For Render, select the API service and open **Environment**.

| Backend setting | Purpose |
| --- | --- |
| `SPEAKING_PROVIDER=groq` | Use `GROQ_API_KEY` from [Groq Console](https://console.groq.com/keys) for both transcription and feedback. |
| `SPEAKING_PROVIDER=openai` | Use `OPENAI_API_KEY` for both steps. |
| Unset selector | Prefer a configured Groq key, otherwise use the OpenAI key. With no keys, work manually. |

Restart the API after changing settings. An explicit selection with a missing key leaves generation disabled. There is no automatic failover. Each permission is tied to the provider shown when requested. A provider change preserves existing drafts and prevents sending earlier recordings to a different provider. Finish existing reviews manually or switch back to the original provider.

- **Groq** sends the recording to [Whisper Large V3 Turbo](https://console.groq.com/docs/speech-to-text) with English selected. New previews also request word timings in that upload. The backend keeps the original transcript and timings private and sends only the transcript, part and questions to [GPT-OSS 20B on Groq](https://console.groq.com/docs/structured-outputs) for feedback. The `openai/` model prefix identifies the model publisher. Both calls go to Groq. Teachers should check answer boundaries, pacing and pronunciation by listening. Pronunciation feedback is a practice suggestion. If feedback fails after transcription, retry using the saved transcript or continue manually and copy selections into the answers.
- **OpenAI** sends audio, part and questions together to [gpt-6.3-astra](https://developers.openai.com/api/docs/models/gpt-6.3-astra) in a Responses request with `store: false`. Observe the [20-minute audio limit](https://developers.openai.com/api/docs/guides/audio-understanding).

Use one WAV, MP3, WebM or M4A file up to 24 MB. Recordings, transcripts and questions may identify people. Remove unrelated voices and identifying details. The API omits account and course fields and the original filename. Two concurrent jobs per replica are shared with homework transcription. Each initial preview allows three attempts total. After an interrupted preview, check again after four minutes. Check provider access, budget and billing alerts before classroom use.

[Feedback style](docs/speaking-transcriber.md#choose-the-feedback-style) defaults to Standard English per review. Teachers can request simple English (A2) in Groq previews in Tools and courses. [Migration 0041](backend/migrations/0041_speaking_feedback_style.sql) keeps the original choice for retries. Changing style in a ready draft requests a separate text preview using only saved feedback, including teacher edits. Apply selected changes or keep the original. The style and one undo step stay private. [Check both workflows on staging](deploy/render.md#verify-feedback-style).

[Transcript updates](docs/speaking-transcriber.md#update-feedback-after-correcting-a-transcript) in both Groq editors let the teacher paste or correct an answer, compare proposed notes individually or in a batch and update organization, vocabulary and grammar. Private draft JSON holds original answers, change tracking and one undo step per field. [PR #98 is deployed on Render staging](deploy/render.md#staging-results-for-pr-98) without a SQL migration. [Keep the API compatible with saved transcript history during rollouts and rollbacks](deploy/render.md#speaking-draft-compatibility). The [live Groq walkthrough](deploy/render.md#verify-transcript-updates) remains open in both workflows.

[Overall feedback suggestions](docs/speaking-transcriber.md#update-overall-feedback) are separate, teacher-initiated Groq text requests using only the four saved IELTS comments. They share the provider concurrency limit and do not consume Azure seconds. Each request has a 30-second provider timeout. [Migration 0040](backend/migrations/0040_overall_suggestion_budget.sql) tracks a shared limit of 10 total requests for overall suggestions, rewrite previews and transcript updates per review per UTC day. The API reserves each attempt before contacting Groq, including retries. Changing the draft version does not reset this limit.

Use synthetic data on staging. Include review records and private audio in backups. Unfinished reviews persist outside the 30-day work draft cleanup. Decide retention and deletion before production.

When the teacher who owns a review confirms deletion, one PostgreSQL transaction removes the review (including any transcript, draft and returned feedback), pronunciation results and file metadata, and queues the recording’s object key in `material_cleanup`. After the five-minute download grace period, the worker deletes the object from private storage and checks its absence with `HEAD`. Failure to delete or verify leaves the job queued for retry. Check that the storage account can delete under `assignments/` and distinguish a missing object from an access error. Backups and copies already downloaded are outside this workflow.

All routes require bearer authentication. Use `/api/courses/{course}` for course reviews. For standalone assessments, use `/api/tools` with the same upload, playback, list, detail, preview, pronunciation, overall feedback, draft and deletion paths. Omit `student_id`, choose part `1`, `2` or `3` and include both `returned=false` and the current `folder_version` when deleting. Only the owner has access. Consent, legacy transcription and returning feedback are course-only operations.

| Method and path | Purpose |
| --- | --- |
| `GET /assignment-files/{id}` | Play a recording that the signed-in user can access. |
| `POST /assignment-files?speaking=true` | Stage a teacher recording using the private upload headers and a unique retry key. |
| `POST /transcriber/folders` and `PUT /transcriber/folders/{id}` | Tools only. Create with `name` and optionally a `reviews` array of `{id, version}` using placement versions for an atomic move. Rename with `name` and the current `revision`. The Tools list includes folders with counts, processing state and confirmation stamps. |
| `PUT /transcriber/move` | Tools only. Send an array of `{id, version, destination}` using the review’s `folder_version` and a folder ID or zero for Ungrouped. A current review already at its destination counts as accepted and keeps its version. A stale version aborts the whole batch. Refetch on conflict. |
| `DELETE /transcriber/folders/{id}?stamp={stamp}&delete_reviews=false` | Tools only. Keep reviews in Ungrouped. Only pass `true` after confirming permanent removal of all contents. A changed stamp or active processing during destructive deletion returns 409. |
| `POST /transcriber` | Tools accepts an optional owned `folder_id`. Omit for Ungrouped. Save `file_id`, `title`, `part` and `questions`. Course reviews require `student_id` and also allow `mock` as the part. Echo the advertised `speech_provider` (`Groq` or `OpenAI`). Use `ai_mode` of `private` or `manual`. Groq previews accept optional `simple_english` (default `false`). For automatic Tools Part 1 Groq previews, include `"part_one":{"duration_ms":180000,"clip":[0,180000]}`. Use a null clip to choose later. Omit the plan for the separate check. Reuse the file ID and initial choice for retries. |
| `POST /transcriber/{id}/pronunciation` | Set `background: true` to start a check with `start_ms`, `end_ms` and the current `attempts` count. The clip must span 1,000–180,000 ms. See [saved word choices and feedback requests](docs/azure-pronunciation.md#api-and-privacy). |
| `GET /transcriber/{id}/pronunciation?job={job}` | Read progress or the saved result using the job ID from HTTP 202 or the review detail. Requires [migration 0037](backend/migrations/0037_pronunciation_jobs.sql). |
| `GET /transcriber` and `GET /transcriber/{id}` | List or open accessible reviews. Students see their own requests and returned results only. |
| `DELETE /transcriber/{id}?version={version}&returned={returned}` | The owner can delete a standalone review or an active course review using the version and returned flag from the list. Tools requires the current `folder_version` query parameter, including zero. An omitted or stale value returns 409. Refresh the client and history before retrying. This revokes recording access immediately and queues the audio for storage cleanup after five minutes. |
| `PUT /transcriber/{id}/consent` | Send `allow`, `speech_provider` and the consent `version`. Combined permission requires `feedback: true`. |
| `POST /transcriber/{id}/preview` | Send the current `generation` and `retry` (true to retry, false to continue manually). |
| `POST /transcriber/{id}/transcript` | Generate or reuse a legacy transcript after transcription-only opt-in. |
| `POST /transcriber/{id}/regenerate` | Tools Part 1 Groq private previews created with `part_one` only. Send the saved `version` and `generation` to apply pending word choices and corrections or retry incomplete feedback. Only an explicit `clip` of two millisecond timestamps can dispatch more audio. Returns the review ID. Reopen to track progress. |
| `POST /transcriber/{id}/overall` | Owner of an authorized, unreleased Groq preview sends the saved version, for example `{"version":3}`. With only `version`, the response is one JSON string containing overall feedback. Include `rewrite_simple_english` with the opposite style (`true` for A2 or `false` for Standard) to preview a rewrite of the saved `notes`, `criteria` and `feedback` as a JSON object. A `transcript_update` request returns a JSON array of strings, one per target in request order. For example, `{"version":3,"transcript_update":[{"answer":0},"grammar"]}` returns an array such as `["Explain what you like.","Check your verbs."]`. The available criterion targets are `coherence`, `vocabulary` and `grammar`. Choose unique zero-based nonempty answers and/or text criteria. The server loads all nonempty answers when criteria are requested. These operations never save changes. A stale version returns 409, incomplete criteria for overall suggestions or an unchanged style return 422 and an exhausted daily allowance returns 429. Accept through the existing draft save. |
| `GET` and `PUT /drafts/transcriber/{id}` | Restore or save a versioned teacher draft with answers, timestamps, criterion comments, overall feedback and optional rubric. Groq drafts also carry private `style` and undo tracking. |
| `POST /transcriber/{id}` | Return the saved `version` with `share_transcript` and rubric `approved`. Generated drafts also require `reviewed_ai: true`. |

## Speaking homework

For a recording collected by a teacher outside homework, see [Speaking Transcriber](#speaking-transcriber).

1. In an active course, open **Assignments → New assignment**. Check **Speaking homework (audio required)**, select the class or an individual student, add instructions and a deadline, then assign the work.
2. Students can **Record audio** for up to ten minutes in a supported browser on localhost or HTTPS, or upload a WAV, MP3, WebM or M4A recording up to 24 MB (24,000,000 bytes). Preview before submitting. Use **Remove recording** to replace it. Closing the form discards unsent recordings. Microphone permission is optional for file uploads.
3. When the backend has a transcription key, the student can opt in to sending the recording to the named provider. This choice starts unchecked on every attempt. Submission only saves the recording to private assignment storage. Use **Load recording** for playback.
4. The course teacher can listen and type a transcript manually. For an opted-in submission, **Generate draft** requests a private transcript. Compare it with the recording and correct it. Check **I reviewed this transcript** to include it with final feedback. Editing the text clears the checkbox. The student receives only the transcript explicitly returned by the teacher. Returning feedback discards the draft. Transcript edits autosave privately. Reconfirm sharing after reopening.
5. Scores and correction requests remain teacher decisions. A requested correction opens a new attempt with its own audio and consent. Earlier feedback and approved transcripts remain in the submission history.

### Speaking API and deployment

Deploy the backend first to apply `0018_speaking_homework.sql` after migration 0017. Existing assignments retain their original behavior. Deploy the frontend after upgrading all API replicas. Follow the [backend provider settings](#transcriber-api-and-deployment) for migration 0029. Send the advertised `speech_provider` with each opt-in. Keep API keys in backend secrets only.

The following endpoints extend the [assignment API](#assignments-and-feedback) under `/api/courses/{course_id}`.

| Endpoint | Behavior |
| --- | --- |
| `POST /assignments` | Set `speaking` to true to require audio. It defaults to false and participates in the creation retry check. |
| `POST /assignment-files?assignment_id={id}` | Stage one audio file using the existing private upload headers, quotas and retry key. Both the request length and streamed bytes are bounded. File validation checks extensions and headers. |
| `POST /assignments/{id}/attempts` | Include `attempt`, `file_id`, optional text and optional `allow_transcription` (default false). Retry with the original consent choice. |
| `POST /assignments/{id}/attempts/{attempt_id}/transcript` | The course teacher can request a draft for an unreviewed, opted-in recording while the student is actively enrolled. Returns a JSON string and caches the draft. Concurrent requests can return 409. |
| `GET /assignments/{id}/attempts` | The teacher can retrieve `draft_transcript` before review. Students see only their own returned `transcript`. |
| `PATCH /assignments/{id}/attempts/{attempt_id}` | Include optional teacher-reviewed `transcript` (up to 50,000 characters) with the usual feedback, score and correction decision. |

The API sends audio under a generic filename to the chosen transcription endpoint with `whisper-large-v3-turbo` on Groq or `gpt-transcribe` on OpenAI. Spoken content and embedded file metadata may still identify the speaker. A replica allows two simultaneous transcription requests. Provider requests time out after 90 seconds. Failed requests can be retried, and interrupted reservations expire after three minutes. A provider request may incur charges even if its response is lost. Refresh to check for a saved draft before retrying.

Submitted audio follows assignment retention in private storage. Drafts and approved text are in PostgreSQL. Unlinked uploads expire after an hour. Submitted recordings and returned transcripts have no automatic deletion schedule. Set retention, deletion and backup policies before production use.

## Shared calendar

Choose **Calendar** in the teacher or student navigation, or open **Weekly calendar** in the administrator workspace. Use **Today**, the week arrows or the date picker to navigate. Select a day to filter the agenda and **Show full week** to restore it. Dates and times use the browser's local time zone. Use **Refresh calendar** after changes in another workspace.

After a teacher activates a course, edits an active course or archives a course, the calendar refreshes the course list when it can do so safely. If you see **Your courses changed**, save any event or attendance edits before choosing **Refresh calendar**.

1. Teachers and administrators choose **New event**, an active course, and either the whole class or one active student. Teachers can only schedule their own courses.
2. Choose a lesson, exam, mock exam, homework deadline, activity, availability window or break. Enter the local start, duration, location, participant notes and optional reminder. A private lesson can include a Google Meet link in the form `https://meet.google.com/abc-defg-hij`.
3. Set the weekly lesson count to 1 for a single lesson or up to 104 for a series. Lessons keep the original local time through daylight-saving changes. A series containing a nonexistent local time must be adjusted before saving.
4. Reschedule, complete or cancel a single occurrence in the agenda. The rest of a series stays unchanged. Cancellation and completion are final and remove the join link.

Students see class events and their own private events while actively enrolled. Completed courses are read-only. Draft and archived courses stay hidden. Teachers and students see assignment deadlines directly from the assignment records. Students with submitted work stop seeing the 24-hour reminder unless the teacher requests a correction. Administrators do not see assignment deadlines or submissions here.

Reminders appear in the open calendar. The app does not send email, create Meet rooms or sync with Google Calendar. Treat participant notes as shared text.

### Calendar API and rollout

Deploy the backend with migration `0015_calendar.sql` after assignment migration `0014`, then deploy the frontend. PostgreSQL stores the original schedule and individually versioned occurrences. No Google API credentials are required.

| Endpoint | Behavior |
| --- | --- |
| `GET /api/calendar?from={seconds}&to={seconds}` | Returns accessible events overlapping the half-open Unix time range and courses available for scheduling. The range can span up to 42 days. Assignment deadlines have negative IDs and are read-only. |
| `POST /api/calendar` | Send a unique `Idempotency-Key` header. The response contains the schedule ID. Use the same key for retries of the same schedule. |
| `PATCH /api/calendar/{event_id}` | Use the occurrence ID and version from GET. Send `{"action":"cancel","version":0}`, `{"action":"complete","version":0}`, or `reschedule` with a new `starts_at` and `duration_minutes`. A stale version returns 409. |

Example of a weekly class schedule

```json
{
  "course_id": 1,
  "kind": "lesson",
  "title": "Speaking practice",
  "starts_at": 1804431600,
  "time_zone": "Asia/Ho_Chi_Minh",
  "duration_minutes": 60,
  "occurrences": 8,
  "location": "Room 2",
  "reminder_minutes": 30
}
```

Omit `student_id` for the class. Set it to an enrolled student ID for a private event. Only a private lesson accepts `meet_url`. Supported kinds are `lesson`, `exam`, `mock_exam`, `homework`, `activity`, `availability` and `break`. Use one occurrence for non-lesson events. Duration is 1–1,440 minutes and an optional reminder is 1–10,080 minutes before the event.

## IELTS rubrics and feedback

Step 21 is [deployed on Render staging](deploy/render.md#staging-results-for-pr-48).

1. Open a submission from [Grading](#personalized-dashboards-and-centralized-grading) or its course. For a Writing answer or text homework, select a passage and choose **Comment on selection**. Pick an **Error category** and type an **Inline comment** or use **Insert saved comment**. Each submission allows up to 50 non-overlapping selections of up to 500 characters each. Each comment can contain up to 1,000 characters.
2. Under **IELTS practice estimates (optional)**, select the tasks you assessed. You can mark Writing on Writing papers and written assignments, including general homework. Speaking is available for speaking homework and papers with Speaking questions. Each submission has one set of scores per selected task. The teacher chooses which Writing tasks the submission covers.
3. Enter all four scores for each selected task from 0 to 9 in half steps. You can leave partial scores and comments in a private draft. Review the estimates and tick **I approve these practice estimates for release**. Changing scores or tasks, or reloading a draft, clears approval.
4. Return the review or grade. The student sees the released scores and highlighted comments. Course points, progress percentages and any separately entered assessment band stay independent of these practice estimates.
5. For homework, select **Request correction** before returning the review to allow another attempt. The student can choose **Start with my previous answer** in an empty draft. After resubmission, **Compare with original** shows the first attempt alongside the revision. Each keeps its own highlights.

### How practice estimates work

The four criteria have [equal weight within each task](https://ielts.org/take-a-test/your-results/ielts-scoring-in-detail). The platform displays a combined Writing estimate only when both tasks are marked. [Task 2 counts twice](https://ielts.org/take-a-test/test-types/ielts-academic-test/ielts-academic-format-writing). For example, task means of 5 and 8 give `(5 + 2 × 8) / 3 = 7`. We use the unrounded means and round each displayed estimate to the nearest half band, with ties going up. This rounding is a classroom convention. Only IELTS can issue official results.

| Rubric | Criteria in score order |
| --- | --- |
| Writing Task 1 | Task achievement, coherence and cohesion, lexical resource, grammatical range and accuracy |
| Writing Task 2 | Task response, coherence and cohesion, lexical resource, grammatical range and accuracy |
| Speaking | Fluency and coherence, lexical resource, grammatical range and accuracy, pronunciation |

### Feedback API and rollout

Upgrade the API through `0024_ielts_feedback.sql` before deploying the frontend. Reopen old grading tabs after upgrading. The migration adds nullable snapshots to attempts and submissions. Earlier results remain readable.

The teacher's [review](#assignment-api) and [grade](#assessment-api-and-rollout) PATCH requests accept these additional fields. This example marks Task 2 and comments on the first word of answer zero.

```json
{
  "marking": {
    "task2": [6, 6.5, 7, 6.5],
    "annotations": [
      {"source": 41, "answer": 0, "start": 0, "end": 3, "quote": "bad", "category": "Vocabulary", "comment": "Use a more specific adjective."}
    ]
  },
  "approve_estimates": true
}
```

Use the attempt or submission database ID as `source`. Use zero for homework and the zero-based question index for a Writing answer. The server matches the exact quote at UTF-8 byte offsets from `start` up to but excluding `end`, after converting line endings to LF. Categories are Grammar, Vocabulary, Coherence, Task response, Spelling, Punctuation and Other.

Private drafts accept `marking` with optional `task1`, `task2`, `speaking` and `annotations`. Use `null` for blanks in a selected task's four scores. Send `approve_estimates` only on return. Invalid selections or scores fail with 400. Incomplete criteria, blank comments or missing approval for selected tasks fail with 422. The server computes and saves `ielts_feedback` with `marking` and `estimates` when the teacher returns the work. It stays null for unreturned work and reviews without IELTS feedback.

## Autosave and recovery

[Teacher and student draft recovery passed on staging](deploy/render.md#staging-results-for-pr-45). For a new deployment, deploy the API with migration `0022_work_drafts.sql` before updating the frontend.

- Assessment answers, essays, homework text and corrections save as you type. Teacher drafts include marks, scores, feedback, correction requests and transcript edits. Files, recordings, transcription consent and transcript sharing choices stay out of autosave.
- Wait for **Last saved**. Reopen the same work after signing in with the same account. The server checks current access, the attempt and any deadline before restoring the latest saved copy. Unconfirmed edits live only in the open form. If the connection fails, keep it open for automatic retry or select **Retry now**.
- If another tab saves first, copy any edits you want to keep, choose **Load saved draft**, then reapply those edits. The server rejects both autosaves and final submissions based on a stale version. Saving never submits work or releases grades.
- The provisional recovery window is 30 days from the last changed save. The API removes expired copies at startup and every six hours while running. Successful submission or return removes the working copy in the same transaction. The policy covers work drafts only. Existing recording, transcription and backup policies are separate.

### Draft API

Use authenticated `GET` and `PUT` at `/api/courses/{course}/drafts/{kind}/{item}/{part}`. The server derives the owner from the session. A new form returns `null` on GET. PUT takes `{"version":0,"content":{"answer":"Opening paragraph"}}` for a new homework draft. Subsequent writes use the returned `version`. Responses include `content` and `saved_at` in Unix seconds.

| Kind | Item | Part | Content |
| --- | --- | --- | --- |
| `answers` | Assessment ID | 1 | `answers` in question order, with empty strings for blanks |
| `homework` | Assignment ID | Next permitted attempt number | `answer` |
| `grade` | Assessment ID | Submission ID | `marks` with nulls for blanks, `feedback`, `band` as text, optional [`marking`](#feedback-api-and-rollout) |
| `review` | Assignment ID | Attempt ID | `feedback`, `score` as text, `revision_requested`, `transcript`, optional [`marking`](#feedback-api-and-rollout) |

Send the current version as `draft_version` with the final submission, grade or review. Omission means zero. Identical draft retries return the saved copy. A stale draft PUT returns 412, a stale final form or closed attempt returns 409 and an expired timer returns 410.

## IELTS simulator and practice

[PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50) added Reading and Writing practice and timed mock sections. The [staging checks](deploy/render.md#staging-results-for-pr-50) confirmed the updated frontend and migration 0026. Open **Practice** in an active course. These sections have their own attempt history. They do not contribute to grades, progress percentages or the teacher’s grading queue.

### Publish a section

1. Choose **New section → Add from question bank**. Pick 1–40 distinct [published questions](#teaching-resources) for a single skill. Type the passage or task context, or use **Attach from library** while the field is empty to copy a passage or document. Keep the attribution.
2. For Reading, use short answers for completion and option lists for multiple choice or matching. For a Not Given task, supply the options in order as `True`, `False`, `Not Given` or `Yes`, `No`, `Not Given`. For Writing, choose a rubric question and select Academic or General Training, Task 1 or 2.
3. Set the mode, time limit and number of attempts (1–100). Write any hints and explanations intended for students separately. The API keeps answer keys, bank explanations and marking notes private.
4. Check your choices before confirming **Publish section**. Everyone enrolled can start. Later question bank edits leave the published copy unchanged.

| Mode | Clock and help | Review |
| --- | --- | --- |
| Practice | Untimed or 1–480 minutes. Students can pause, resume and open hints. | Item marks for Reading and any student explanations after each attempt. |
| Timed mock | 1–480 minutes. No hints or pauses. | Students see their responses and Reading total after each attempt. Only the last allowed attempt shows item marks and explanations. |

### Take a section

Choose **Start practice** or **Start mock**. A timed attempt includes the [extra minutes](#timing-and-extra-time) assigned at start. The clock continues through a reload or lost connection. Only **Pause practice** stops it. Choose **Resume practice** to keep working.

Use the numbered buttons to revisit answers and flags. To mark a passage, choose **Add highlight**, select text and choose **Highlight selection**. Answers, highlights, private notes, flags and the current question autosave together. Writing shows a live word count and supports self-review without a score or band estimate.

Wait for **Last saved** before leaving. Choose **Submit attempt** to finish early. At expiry the server automatically finalizes the last saved work, even if the browser is offline. Unsaved changes are excluded. Use **Review attempt** to reopen a result or **Try again** to start with blank answers if attempts remain.

### Practice API and rollout

Deploy the backend with [migration 0026](backend/migrations/0026_practice.sql) before the Step 23 frontend. Include both practice tables in private database backups. Attempt content stays with its history and falls outside the 30-day work draft cleanup. The `practice_status` view treats an unpaused attempt as final at its deadline without a background job.

Use bearer authentication under `/api/courses/{course}`.

| Method and path | Purpose |
| --- | --- |
| `GET /practice` | List section summaries and the current learner’s attempt counts. |
| `POST /practice` | Teacher publishes with an `Idempotency-Key`, title, mode (`practice` or `mock`), minutes or null, attempts, passage and tasks. Each task identifies a bank item by `item`, `revision` and `kind`, with optional `hint` and `review`. |
| `GET /practice/{section}` | Teacher preview or the learner’s latest attempt. Add `?number=1` for a particular attempt. |
| `POST /practice/{section}` | Send `action` (`start`, `pause`, `resume` or `submit`), the one-based attempt `number` and current `version` (zero at start). |
| `GET` or `PUT /drafts/practice/{section}/{number}` | Restore or save the active learner’s work. PUT takes `version` and `content` with `answers`, `flags`, `notes`, sorted non-overlapping `highlights` (UTF-8 byte ranges) and zero-based `current` question index. |

## Assessments and grades

1. Teachers open an active course and choose **Assessments → New assessment**. Choose a quiz, IELTS exam, mock exam, mid-course assessment or final assessment. Add questions, points, answer keys and any rubrics. **Save draft** keeps the paper private. Review it before **Publish assessment**, which locks the paper and shares it with the whole class.
2. Students choose **Assessments** in the course to see **Assessments and grades**. Answers [autosave privately](#autosave-and-recovery). Answer every question before selecting **Submit answers**. Each student can submit once. Use classroom audio for listening and add notes after speaking in person. Schedule exam times separately in the [shared calendar](#shared-calendar).
3. The server awards all or none of each objective question's points. Multiple choice uses an exact option. Short answers ignore case and surrounding whitespace. A paper with any rubric questions stays pending until the course teacher grades it.
4. Teachers select a submission, award whole points against each rubric, add feedback and optionally enter an indicative IELTS band from 0 to 9 in half steps. **Return grade** is final. Teachers can also return feedback on automatically scored papers. Wait for **Last saved** before switching students.
5. After submitting, students can choose **Back to assessments** from an open paper or **Refresh assessments** from the list. Open the graded paper to see skill totals and feedback. Answer keys stay private. Removing enrollment blocks access. Completed courses keep read-only results and archived courses are hidden.

### Timing and extra time

Leave **Time limit** blank for untimed work or set 1–480 minutes before publishing. Under **Students**, set 0–240 extra minutes per learner and choose **Save time** before they start. Only roster managers see the settings. Students see their own allotted time. Changing the allowance affects future starts only.

**Start assessment** reveals the questions and starts a server clock. Reloading, leaving the page and reconnecting preserve the deadline. Submit before time runs out. Expiry closes an assessment without automatic submission. Automatic submission currently applies only to timed sections under [Practice](#ielts-simulator-and-practice). Homework deadlines still allow late submissions.

### Assessment API and rollout

See the [library rollout](#library-api-and-rollout) for question reuse. Set an optional integer `minutes` on a paper. Update an allowance with `PATCH /api/courses/{course_id}/enrollments/{student_id}` and the roster member’s `version` and `extra_minutes`. PostgreSQL holds the papers, answers and grades. Include these private records in the database backup. All routes below use the prefix `/api/courses/{course_id}/assessments` and bearer authentication.

| Method and suffix | Behavior |
| --- | --- |
| `GET` | Lists teacher drafts and review counts or a student's published papers and grade history. |
| `POST` | Create a draft with a unique `Idempotency-Key` and a paper like the example below. Reuse the key for identical retries. |
| `GET /{id}` | Returns the paper, version, publication state and submissions visible to the caller. |
| `PATCH /{id}` | Send `{"action":"edit","version":0,"paper":{...}}` or `{"action":"publish","version":1}` with the current version. Stale edits and changes to published papers return 409. |
| `POST /{id}/start` | Start a timed paper once. Repeating while open keeps the same deadline. Fetch the detail again for questions and timing. |
| `POST /{id}/submissions` | Send `{"answers":["Paris","My response"]}` in question order. An identical retry returns the saved ID. Changed answers return 409. |
| `PATCH /{id}/submissions/{submission_id}` | Send `{"marks":[null,4],"feedback":"Good examples.","band":6.5}`. Use null for automatic marks. The server calculates the total. |

```json
{
  "title": "Week 4 practice",
  "kind": "mock_exam",
  "instructions": "Use the passage from today's lesson.",
  "questions": [
    {"skill":"reading","format":"choice","prompt":"Where does the story begin?","points":1,"options":["Paris","Rome"],"correct":"Paris"},
    {"skill":"writing","format":"manual","prompt":"Summarize the story.","points":5,"rubric":"Up to 3 for accuracy and 2 for cohesion."}
  ]
}
```

A paper has 1–100 questions worth 1–100 points each. Supported kinds are `quiz`, `exam`, `mock_exam`, `mid_course` and `final`. Reading, listening, grammar and vocabulary allow `choice` (2–8 unique options), `short` (one correct answer) or `manual` (visible rubric). Writing, speaking, participation and homework completion (`homework`) require manual grading.

## Attendance and progress reports

In **Weekly calendar**, the course teacher or an administrator can complete or cancel a lesson, exam, mock exam or activity in an active course. Open **Attendance** on that occurrence. A class register lists currently active students. An individual session lists only its recipient. Check the roster before recording past sessions.

- For a completed event, choose **Present**, **Late**, **Absent**, **Excused absence** or **Cancelled by student**.
- For a cancelled event, choose **Cancelled by teacher** or **Cancelled by student**.
- Choose **Save attendance** to save changed rows together. To correct an entry, change its status or choose **Unmarked** to clear it. Each week of a series has its own register. Reload after a conflicting change.

Choose **Progress** on the course card or inside the course. Teachers see **Class progress** with an overview of active students and individual reports. Students see **My progress**. Under **Lesson progress and vocabulary**, students can mark each published lesson complete and save private vocabulary notes. Teachers see completion, assessment bands and the course target. Personal profile bands and vocabulary notes stay private. Use **Refresh progress** to see work saved in another panel or session. Save edits before refreshing.

### How to read the report

- Attendance is (present + late) divided by (present + late + absent). Unmarked, excused and cancelled entries are excluded. The recent trend shows up to six occurrences with counted attendance, newest first.
- Lesson completion uses student check-offs for published lessons. Homework uses the latest attempt per assigned student. A correction request reopens the task until resubmission. Missing or reopened work past its deadline counts as overdue.
- Assessment and skill percentages divide earned points by possible points across graded submissions. Zero scores count. A dash indicates no eligible records. Class rates pool the underlying counts and points. Skills appear lowest first.
- Follow-up flags show recorded absences and overdue homework. Common mistakes show up to five objective questions missed by at least two students. These are prompts for teacher review.
- Reports require active enrollment. Removal revokes access and re-enrollment restores recorded history. Completed courses are read-only. Draft and archived courses have no progress report.

### Progress API and rollout

Deploy the backend with SQLx migration `0017_progress.sql` after `0016_assessments.sql`, then deploy the frontend. The new tables are in PostgreSQL. Earlier calendar entries have no attendance marks until a teacher or administrator records them. No credentials or object storage changes are required.

| Authenticated endpoint | Behavior |
| --- | --- |
| `GET /api/calendar/{event_id}/attendance` | Returns the occurrence version, cancellation state and eligible roster with enrollment versions and existing marks. |
| `PATCH /api/calendar/{event_id}/attendance` | Send changed entries such as `{"version":1,"entries":[{"student_id":42,"enrollment_version":0,"status":"late"}]}`. A successful save returns the next event version. Stale versions or ineligible students reject the entire batch with 409. |
| `GET /api/courses/{course_id}/progress` | Returns one record per active student for the course teacher, or only the enrolled caller's record for a student. The report excludes answer keys and submitted answers. |
| `PATCH /api/courses/{course_id}/progress/lessons/{lesson_id}` | Students send `{"version":0,"completed":true,"vocabulary":"cohesion"}` using the report version for that lesson. Vocabulary is limited to 2,000 characters. The response is the new version. |

## Messaging and notifications

Teachers and students can open **Inbox → Messages**, choose a course and select a conversation. The audience is shown above the message box.

| Conversation | Who can read it | Who can post |
| --- | --- | --- |
| Class announcements | The course teacher and enrolled students | Teacher |
| Published lesson discussion | The course teacher and enrolled students | Everyone in the course |
| Private conversation | The course teacher and one enrolled student | Both participants |
| Assignment comments | The course teacher and one eligible student, even for class assignments | Both participants |

Enrolling gives access to earlier class posts. Removing enrollment revokes access. Unpublishing a lesson hides its discussion. Completed courses retain read-only history and safety controls. Draft and archived courses have no inbox access.

**Notifications** shows up to 40 items, unread first. Opening a conversation marks the displayed messages as read. Use **Mark visible as read** for the listed alerts. The unread count covers all eligible alerts. In **Settings**, users can independently hide message notifications and course activity. Both start enabled. Turning a category back on restores eligible alerts and their saved read status.

Teachers can toggle **Private preview processing** and **Pronunciation assessments** independently in **Inbox → Settings**. Both start enabled. The teacher who owns the review sees an in-app notification when a private preview or pronunciation check finishes. Choose **Open preview** for a Groq or OpenAI draft. Choose **View results** to open the saved assessment or **Review and retry** to inspect a failure before deciding whether to retry. Dismissing a popup keeps the Inbox item unread. Opening the result marks it read. See how [private preview alerts](docs/speaking-transcriber.md#private-preview-notifications) and [pronunciation alerts](docs/azure-pronunciation.md#assessment-notifications) protect review privacy.

Course activity covers the last 30 days, including new assignments, deadlines within 24 hours for outstanding work, submissions, feedback, published assessments, grades, upcoming events within their configured reminder window and schedule changes. Reminders follow the current submission and calendar state. Message alerts remain available while the posts are visible. The inbox normally refreshes about once a minute outside the inbox or while viewing notifications. Normal polling pauses after three minutes without activity. During an active private preview or pronunciation check, the teacher’s Inbox refreshes silently about every six seconds. Automatic polling pauses in hidden tabs and resumes on return or interaction. Use **Refresh inbox** for an open conversation. Delivery is in-app only.

**Block sender** hides each participant's posts from the other in that course, including announcements, and prevents private sends. The person who blocked can undo it in **Settings**. **Report** sends the selected message, reason, course and both email addresses to the administrator queue. Administrators can dismiss an individual report or hide a message for everyone and close all its reports. They cannot browse conversations. Hidden messages and decisions remain in PostgreSQL.

### Messaging API and rollout

Apply `0019_communication.sql` after migration 0018 on the backend before deploying the frontend. No new secrets, worker processes or object storage settings are required. Serve the frontend over HTTPS in production for browser-generated send keys.

| Authenticated endpoint | Behavior |
| --- | --- |
| `GET /api/inbox` | Returns courses, alerts, unread count, blocked senders and preferences for the signed-in student or teacher. |
| `POST /api/inbox/announcements` | Teachers send a JSON array of up to 40 Inbox item IDs for private previews and pronunciation checks. Older clients may still send numeric pronunciation job IDs. Returns only newly claimed IDs for eligible unread notifications. This leaves read receipts unchanged. |
| `PATCH /api/inbox` | Teachers can include `private_previews` and `pronunciation` in preferences. Omitted settings keep their saved values. Send `{"action":"read","items":["message-42"]}` for up to 50 visible IDs, `{"action":"preferences","messages":true,"activity":false}` or `{"action":"unblock","course_id":1,"blocked_id":2}`. |
| `GET /api/courses/{course_id}/messages` | Lists available topics and up to 50 messages. Defaults to announcements. Pass a returned `thread` and optionally `before` with the oldest message ID for earlier posts. |
| `POST /api/courses/{course_id}/messages` | Send `thread` and plain text `body` of up to 4,000 characters. Reuse the same `Idempotency-Key` header only when retrying that send. |
| `POST /api/courses/{course_id}/messages/{message_id}` | Send `{"action":"block"}` or `{"action":"report","reason":"Spam"}` with up to 1,000 characters of explanation. |
| `GET /api/admin/message-reports` | Lists up to 50 open reports, oldest first. |
| `PATCH /api/admin/message-reports/{id}` | Send `{"hide":true}` to hide or `{"hide":false}` to dismiss. A stale decision returns 409. |

## Run the frontend

Install Node.js 20+ and npm for the [Trunk hook](frontend/stage-praat.mjs) that stages the pinned Praat runtime. The browser loads this runtime only on request.

Install Trunk once if it is not already available:

    cargo install trunk
    rustup target add wasm32-unknown-unknown

In a separate terminal, start the Leptos browser development server:

```bash
cd frontend
trunk serve --open
```

Keep this terminal open too. The browser application is served at http://127.0.0.1:8080 and calls the backend on port 3000. Log in with a user from the authentication API. Teachers and students start on [Courses](#teacher-and-student-workspaces). Stop either server with `Ctrl+C` in its terminal.

## Check the frontend

```bash
cargo check -p english-platform-frontend --target wasm32-unknown-unknown
```
