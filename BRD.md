# Business Requirements Document (BRD)

## English Teaching Platform

**Document status:** Product roadmap agreed, Steps 18 and 23 in progress<br>
**Version:** 0.2<br>
**Updated:** 31 December 2026<br>
**Planning references:** [Roadmap](#14-ielts-learning-roadmap) · [Acceptance checklist](checklist.md#ielts-learning-roadmap) · [Project memory](PROJECT_STATUS.md#roadmap-decisions)

## Confirmed Product Direction

The initial product is intended for one English tutor and their adult students. It will be a free, web-based platform focused on IELTS learning, including courses, exams, and mock exams. The first phase will support offline/in-person teaching and help the tutor and students track scheduled activities through a shared calendar. Current one-to-one online lessons may continue to use Google Meet, but built-in live classes are not part of the MVP.

The tutor may propose course content and lesson plans. The platform administrator can review successful proposals and convert them into approved curricula for future students. Teachers may use Groq or OpenAI to prepare private transcripts and draft Speaking feedback under the platform agreement. Teachers control correction, scoring and release.

**Technology direction:** The platform uses Leptos for the Rust web interface, Axum for the Rust API and PostgreSQL for relational data.

## 1. Executive Summary

IELTS Classroom supports one independent tutor, adult students and an administrator. Courses, lessons, homework, assessments, messages, attendance and progress reports are available on staging. [Step 18](checklist.md#step-18--production-deployment) covers the remaining launch checks.

The next release should help students decide what to practice between lessons, recover unfinished work and turn feedback into measurable improvement. The tutor should be able to reuse materials, review work across classes and spend less time on repetitive marking. Sections 4–7 describe the target experience. Section 14 distinguishes planned work from the existing product.

## 2. Business Objectives

The platform should:

1. Make English teaching easier to plan, deliver, and manage.
2. Give students a structured learning journey with clear next steps.
3. Improve communication between teachers and students.
4. Track learning activity, assessment results, and English-skill progress.
5. Reduce manual administration for teachers and school administrators.
6. Support individual tutoring, group classes, online learning, and blended learning.
7. Keep future exam formats and business models open for evaluation while prioritizing IELTS.

## 3. Product Vision

Create a practical English learning environment where teachers can teach efficiently and students can learn consistently, receive useful feedback, and clearly measure their improvement.

**Proposed value proposition:**

> A complete workspace for English teachers to manage teaching and for students to learn, practice, and measure their progress.

## 4. Target Users and Stakeholders

### 4.1 Students

Students are adults preparing for IELTS. They may be studying for a specific target band score and need structured courses, practice, exams, and mock exams.

Their main needs are to:

- Find the right course and understand its learning goals.
- Understand what to study next.
- Attend lessons and access materials.
- Submit homework and receive feedback.
- Practice listening, speaking, reading, writing, grammar, and vocabulary.
- Monitor progress toward a personal goal.

### 4.2 Teachers

The initial teacher is one independent English tutor. The platform may support additional tutors or language schools in a future phase.

Their main needs are to:

- Create and reuse lessons.
- Organize classes and schedules.
- Assign and review homework.
- Give feedback and grades.
- Track each student’s strengths and weaknesses.
- Communicate with students efficiently.
- Produce progress reports without excessive manual work.

### 4.3 Administrators

Administrators manage platform operations, users, courses, content, support and reporting. Payment administration depends on a future business decision.

### 4.4 Parents or Guardians

The current audience is adults. Reconsider guardian access only if the audience changes and the privacy model is reviewed.

## 5. Problems to Solve

### 5.1 Teacher problems

- Lesson materials are scattered across multiple tools.
- Attendance, homework, and grades are tracked manually.
- It is difficult to identify individual student weaknesses.
- Communication is fragmented across messaging applications.
- Progress reports take too much time to prepare.
- Existing lesson materials are difficult to reuse.

### 5.2 Student problems

- Learning resources are difficult to organize.
- Students do not always know what to study next.
- Feedback may be delayed or unclear.
- Learning progress is difficult to measure.
- Students forget class schedules and assignment deadlines.
- Speaking practice opportunities are limited.

### 5.3 Business problems

- Multiple classes, teachers, and enrollments are difficult to manage.
- Student engagement and retention are not visible in one place.
- Operational reporting is mostly manual.
- Repeating course setup and marking across classes takes time away from teaching.

## 6. Product Scope

### 6.1 User accounts and profiles

The platform shall allow users to:

- Register as a student and sign in by email. Phone and social sign-in remain possible future options.
- Receive teacher or administrator access only through authorized account management.
- Create and edit a personal profile.
- Manage password, account security, and notification preferences.
- Upload a profile photo.

Student profiles should support English level, learning goals, target outcomes, interests, and areas for improvement.

Teacher profiles should support teaching experience, certifications, specializations, availability, biography, and optional introduction media.

### 6.2 Placement testing and IELTS level assessment

Students should be able to complete an initial assessment covering IELTS-related reading, listening, writing, and speaking skills. The system should produce an indicative result and recommend a suitable course, learning path, or target band progression.

Preserve a dated baseline for each skill, including any skills still awaiting teacher assessment. Combine the baseline, target band, optional test date and available study time into an editable weekly plan. Show the reason for each recommendation and let the tutor adjust it. A student without an exam date can still follow weekly milestones. Use IELTS skill categories first.

### 6.3 Course and class management

Teachers and administrators shall be able to:

- Create courses and classes.
- Define level, objectives, duration, schedule, and class size.
- Support one-to-one and group classes.
- Enroll or remove students.
- Manage draft, active, completed and archived courses.
- Duplicate course and lesson structures.

Each course should include a description, learning objectives, lesson count, required materials and assessment criteria.

### 6.4 Lesson and content management

Teachers shall be able to create lessons containing:

- Lesson objectives and instructions.
- Vocabulary and grammar explanations.
- Reading passages.
- Listening audio and video.
- Speaking activities.
- Writing tasks.
- Images, documents, links, and interactive exercises.
- Homework and review activities.

Students shall be able to view lessons, access materials, take notes, mark activities as complete, review previous lessons, and ask lesson-related questions.

The platform should provide a reusable content library with search, categories, levels, tags, permissions, draft/published states, and content versioning.

### 6.5 Calendar and class scheduling

The MVP should support offline/in-person teaching and calendar-based tracking rather than built-in live classes. Teachers and students should be able to view scheduled classes, exams, mock exams, homework deadlines, and other learning activities in a shared calendar.

Required capabilities include creating events, assigning events to a class or student, setting recurring lessons, adding locations or notes, setting reminders, recording attendance, and marking events as completed, cancelled, or rescheduled.

For current one-to-one online lessons, the teacher may attach a Google Meet link to a calendar event. Built-in video conferencing and deeper video-provider integration are future considerations.

### 6.6 Assignments and homework

Teachers shall be able to create assignments for individual students or classes, define due dates, attach resources, review submissions, provide scores and comments, and allow resubmission.

Students shall be able to view assignments, receive deadline reminders, submit text, documents, images, audio, or video, review feedback, and submit corrections.

The system should retain submission history and display status such as not started, submitted, late, reviewed, or resubmission requested.

### 6.7 Skills practice

The platform should support practice for:

- Listening.
- Speaking.
- Reading.
- Writing.
- Grammar.
- Vocabulary.
- Pronunciation and spelling.

Practice types may include flashcards, quizzes, dictation, matching exercises, reading comprehension, dialogue practice, writing prompts, and review tests.

Students should be able to revisit released mistakes, see explanations and try related questions. A private notebook should show the original response, the released correction, teacher feedback, retry history and next review date. Schedule vocabulary and mistake reviews based on prior attempts. Keep practice results separate from formal grades.

### 6.8 Speaking homework and transcription assistance

Students should be able to record or upload speaking homework, listen to their own recordings, and submit audio files to the teacher. Teachers should be able to listen to submissions, add comments, and review an automatically generated transcript.

Speaking homework allows optional transcription with student consent. The teacher reviews and corrects it before release and remains responsible for final feedback and evaluation. See [AI scope](#ai-scope) for later proposals.

**Approved 26 December 2026** — [Speaking Transcriber](docs/speaking-transcriber.md) starts before Listening. Teachers can bring a private recording from class, enter numbered questions, review the transcript by question and optionally release a teacher-scored Speaking practice estimate.

### 6.9 Assessment and grading

The platform shall support quizzes, mid-course assessments, final assessments, teacher-created tests, automatic scoring for objective questions, and manual scoring for writing and speaking.

Teachers should be able to use rubrics and configure assessment categories such as grammar, vocabulary, listening, reading, speaking, writing, participation, and homework completion.

Students should see released results, feedback and grade history. Show practice estimates separately from raw scores and course percentages. The tutor approves all Writing and Speaking grades. The platform cannot issue official IELTS results.

#### Assessment modes

| Mode | Timing and attempts | Feedback and review |
| --- | --- | --- |
| Practice | Optional timer, pause and resume, repeat attempts | Configurable hints, explanations and retries on released material |
| Mock exam | Timed sections, restricted pauses, configurable retakes, automatic submission on expiry | Review after completion according to the release policy |
| Formal assessment | Teacher sets timing, accommodations and attempt limits | Teacher controls release of results, explanations and answers |

Save answers in every mode. Reconnecting must preserve time limits, attempt counts and submitted answers. A saved draft is never a final submission. Keep restricted questions and answers out of practice, search, feedback and exports until authorized for release.

#### IELTS tasks and marking

| Skill | Target experience |
| --- | --- |
| Reading | Passage beside questions, highlights, notes, flags and navigation by answer status. Support matching, multiple choice, True/False/Not Given, Yes/No/Not Given and completion tasks. |
| Listening | Integrated audio, controlled playback during exams and replay or speed controls during practice. Support maps, diagrams and completion tasks. Release transcripts according to the review policy. |
| Writing | Academic and General Training Tasks 1 and 2, word count, timer, recoverable drafts, inline comments, version comparison and teacher-provided models. |
| Speaking | Part 1 interview, timed Part 2 cue card preparation and Part 3 discussion. Support recording, playback, timestamped feedback, approved transcripts and comparison with earlier attempts. |

For Writing, record task achievement or task response, coherence and cohesion, lexical resource, and grammatical range and accuracy. Weight Task 2 more heavily than Task 1. For Speaking, record fluency and coherence, lexical resource, grammatical range and accuracy, and pronunciation. Use the [IELTS scoring guidance](https://ielts.org/take-a-test/your-results/ielts-scoring-in-detail) when designing rubrics. A generic quiz percentage cannot establish an IELTS band.

### 6.10 Progress tracking and dashboards

The student home page should show today's plan, the next activity, deadlines, exam countdown when available and recent feedback. **Practice** groups revision, vocabulary and mock tests. **Progress** shows course completion, attendance, homework, score history and skill gaps against personal goals.

The teacher home page should show today's schedule, submissions awaiting review and students needing follow-up. **Grading** combines authorized submissions across courses. Teachers can filter the queue, open the next item, reuse comments, compare attempts and request corrections. **Teaching resources** groups curricula, reusable questions and materials. Keep detailed class and individual reports one step away from the overview.

Both roles retain access to courses, calendar, inbox and profile. Link each reminder to the relevant work and avoid duplicate alerts.

Administrators should have reports for enrollment, activity, attendance, course completion, teacher workload, and revenue when payments are enabled.

### 6.11 Communication

The platform shall support:

- One-to-one teacher-student messaging.
- Class announcements.
- Assignment comments.
- Lesson discussion threads.
- Email, in-app, or push notifications.
- Reporting and blocking controls.

### 6.12 Scheduling and attendance

Teachers and administrators shall be able to:

- Create recurring class schedules.
- Define teacher availability.
- Book private lessons.
- Reschedule or cancel lessons.
- Set holidays and breaks.
- Record attendance and late arrival.

Attendance statuses should include present, late, absent, excused absence, cancelled by teacher, and cancelled by student.

### 6.13 Payments and subscriptions

The first version will be free and will not require payment or subscription management. The business may research paid courses, subscriptions, private lesson payments, and teacher payouts in a future phase.

Payment functionality is out of scope for the MVP.

### 6.14 Administration

Administrators shall be able to:

- Manage users, roles, and permissions.
- Approve teacher profiles.
- Manage courses, classes, enrollments, and content.
- Manage payments and refunds when enabled.
- Handle support requests, reports, and complaints.
- Configure platform settings.
- Review audit logs and operational reports.

### 6.15 Curriculum proposal and approval

The platform should support a flexible curriculum process:

- The teacher can propose the content, structure, duration, objectives, and lesson sequence for a course.
- The administrator can review the proposal and request changes.
- An approved proposal can be published as an official curriculum.
- Published curricula can be reused for future students or classes.
- The platform should retain the difference between a teacher proposal, an approved curriculum, and a currently delivered course.

The initial course model should support long-form courses, including courses lasting approximately 16 months, as well as shorter modules, exam preparation blocks, and mock-exam periods.

## 7. Core User Journeys

### 7.1 Student journey

1. Register an account.
2. Join a course through enrollment and record goals and available study time.
3. Establish a starting level with a diagnostic or an existing assessment.
4. Follow the weekly plan, attend lessons and resume unfinished work.
5. Complete practice, homework and timed assessments under the applicable rules.
6. Review released feedback, revisit mistakes and retry related exercises.
7. Compare later results with the baseline and agree on next steps with the tutor.

### 7.2 Teacher journey

1. Create a teacher profile.
2. Define availability.
3. Create or select a course.
4. Schedule classes and enroll students.
5. Prepare and deliver lessons.
6. Assign homework and practice.
7. Review the grading queue, annotate work and return rubric feedback or request a correction.
8. Use recurring mistakes and skill trends to adjust lessons and individual plans.
9. Share progress reports with authorized recipients.

### 7.3 Administrator journey

1. Configure the platform.
2. Approve teachers and courses.
3. Manage users and class enrollment.
4. Monitor activity, attendance, and results.
5. Handle support and complaints.
6. Review business and operational reports.

### 7.4 Curriculum approval journey

1. The teacher proposes a course structure and teaching plan.
2. The administrator reviews the proposal and student response where available.
3. The administrator requests revisions or approves the curriculum.
4. The administrator publishes the approved curriculum for reuse.
5. The teacher creates an independent course from the template and enrolls students separately.

## 8. MVP Requirements

The first release should include:

1. User registration, authentication, and role-based access.
2. Student and teacher profiles.
3. Course and class management.
4. Lesson creation and material upload.
5. Student enrollment.
6. Assignment creation, submission, and feedback.
7. Basic quizzes and grading.
8. Attendance tracking.
9. Student and teacher dashboards.
10. Basic messaging and notifications.
11. Basic student progress reports.
12. Calendar and scheduling for lessons, exams, mock exams, and homework deadlines.
13. Google Meet links attached to one-to-one calendar events.
14. Speaking homework upload and AI-assisted draft transcription.
15. Teacher curriculum proposals and administrator approval.

## 9. Out-of-Scope for the Initial MVP

**Deferred until there is a demonstrated need.** Keep Google Meet links for one-to-one lessons. Revisit native apps, built-in video, offline course packs, parent access, marketplaces, corporate portals, payments and additional exam types only through a separate scope decision. AI experiments have their own [limits](#ai-scope).

**Exclude from the product direction.** Avoid public student rankings, virtual currencies, social feeds, intrusive webcam proctoring, official-looking IELTS certificates, blockchain credentials, unlimited AI access and automated final grading of essays or speaking. Prioritize private progress and teacher feedback.

## 10. Non-Functional Requirements

### Performance

- Main pages should load quickly under normal network conditions.
- Audio and video should stream reliably.
- The system should support the expected number of simultaneous users and classes.

### Security

- Secure authentication and authorization.
- Role-based access to classes, content, and performance data.
- Encryption for sensitive data in transit and at rest where appropriate.
- Secure file upload validation.
- Account recovery and session management.
- Audit logs for important administrator actions.

### Privacy and safety

- Clear privacy policy and consent management.
- If guardian access is ever introduced, restrict it to linked children and review consent and safety controls first.
- User control over recordings and personal information.
- Appropriate retention and deletion policies.

### Usability and accessibility

- Responsive design for desktop, tablet, and mobile browsers.
- Simple navigation for users with different technical abilities.
- Clear error messages and system feedback.
- Support for adjustable text size, color contrast, visible keyboard focus, accessible labels and audio controls.
- Individual exam accommodations should apply consistently when a learner starts or resumes an attempt.

### Reliability and scalability

- Regular data backups.
- Error logging and service monitoring.
- Recovery procedures for failed uploads or interrupted submissions.
- Automatically save unfinished answers, essays, homework and grading comments. Show when work was last saved, warn when changes are pending and detect conflicting edits. Recover saved work only after confirming the user's identity and continued access.
- Architecture that can scale from individual tutors to schools or a marketplace.

## 11. Business Rules

- Teachers may only access classes and students assigned to them.
- Students may only access courses and materials in which they are enrolled or explicitly granted access.
- Assignment submissions should retain a history of previous attempts.
- Only authorized users may view recordings and student performance data.
- Assessment results should follow the configured grading rules and rubric.
- Deleted users, courses, and classes should be archived where practical instead of permanently removed.
- Keep student data out of copied materials. Only original, teacher-created or appropriately licensed content may enter the question and resource libraries.
- Keep private tutor notes separate from student-visible feedback and reports. Enforce permissions when opening, recovering or exporting work.
- Scored submissions retain the question, rubric and answer versions used at the time of the attempt.

## 12. Success Metrics

The platform should track:

- Registered students and teachers.
- Student activation rate.
- Weekly and monthly active users.
- Course enrollment rate.
- Lesson attendance rate.
- Assignment completion rate.
- Average learning time.
- Course completion rate.
- Improvement between initial and later assessments.
- Teacher time saved on administration.
- Student retention rate.
- Student and teacher satisfaction.
- Paid conversion and recurring revenue when monetization is enabled.

For the next release, compare draft recovery after interruptions, median time from submission to returned feedback, weekly plan completion and repeat mistakes on comparable tasks. Record a baseline before setting targets. Track practice and graded work separately.

## 13. Risks and Mitigations

| Risk | Potential impact | Mitigation |
|---|---|---|
| Live video is expensive and complex to build | Delayed MVP and reliability issues | Integrate an established video provider first |
| AI feedback is inaccurate | Reduced trust and poor learning advice | Label AI feedback clearly and retain teacher review |
| Students do not maintain regular usage | Low completion and retention | Add reminders, clear goals, and progress visibility |
| Teachers resist new workflows | Low adoption | Keep lesson, grading, and assignment workflows simple |
| Content quality is inconsistent | Poor learning outcomes | Add content review and publishing permissions |
| Children use the platform | Higher safety and privacy obligations | Add guardian controls, consent, moderation, and restricted communication |
| Payments introduce operational complexity | Refund and support burden | Defer payments or launch with a limited payment model |

## 14. IELTS learning roadmap

The [current launch work](checklist.md#step-18--production-deployment) remains active. The following steps guide future development alongside it. They do not change production readiness or set release dates. Feature IDs refer to the agreed recommendations. See the [acceptance checklist](checklist.md#ielts-learning-roadmap) for verification.

### Next release priorities

| Rank | Student or teacher outcome | Feature | Step |
| --- | --- | --- | --- |
| 1 | Recover unfinished work after an interruption | F01 Autosave and recovery | 19 |
| 2 | Review submissions across courses in one place | F10 Grading workspace | 20 |
| 3 | See the next useful action at sign-in | F02 Personalized dashboards | 20 |
| 4 | Understand Writing and Speaking feedback by criterion | F08 IELTS rubrics | 21 |
| 5 | Reuse questions without changing published assessments | F05 Question bank | 22 |
| 6 | Rehearse all four skills under timed conditions | F06 IELTS simulator | 23 |
| 7 | Retry exercises with explanations | F07 Practice mode | 23 |
| 8 | Revisit errors and track corrections | F09 Mistake notebook | 25 |
| 9 | Follow a weekly plan suited to goals and available time | F04 Individual study plans | 24 |
| 10 | Recall vocabulary through scheduled review | F11 Flashcards and F12 Spaced repetition | 25 |

### Delivery sequence

Ranking expresses user value. The sequence groups related work and dependencies. For example, the diagnostic informs the study plan, and the question bank supplies practice and revision.

| Step | Priority | Planned scope |
| --- | --- | --- |
| 19 | Critical | F01 Recoverable drafts and F24 accessible controls, text, audio and exam accommodations |
| 20 | High | F02 Role-specific home pages and F10 grading across courses with saved comments |
| 21 | High | F08 Criterion-based rubrics and F15 inline writing corrections, revised drafts and reusable feedback |
| 22 | High | F05 Versioned question bank and F14 searchable teaching resources |
| 23 | High | F06 Four-skill exam simulator and F07 repeatable practice with controlled explanations |
| 23A–C | [Automatic Part 1 review deployed](deploy/render.md#staging-results-for-pr-107) | Check [automatic feedback and recovery](deploy/render.md#verify-automatic-part-1-review), [folder organization and deletion](deploy/render.md#verify-private-review-folders), [transcript updates](deploy/render.md#verify-transcript-updates), [feedback style](deploy/render.md#verify-feedback-style), [overall suggestions](deploy/render.md#verify-overall-feedback), [word review and sound details](deploy/render.md#verify-pronunciation-sound-details), Praat fallback and [notifications](deploy/render.md#verify-speaking-notifications-on-staging) on staging. Step 23B.1e tutor validation follows before Listening. |
| 24 | High | F03 Diagnostic assessment, F04 weekly plans, F23 exam countdown and F31 rule-based recommendations |
| 25 | High | F09 Mistake notebook, F11 flashcards, F12 spaced repetition and F13 focused grammar practice |
| 26 | Medium | F16 Skill trends and target gaps, F21 PDF and CSV reports, F22 student portfolios |
| 27 | Medium | F17 Private tutor notes, F18 lesson preparation, F19 bulk actions, F20 configurable reminders and F25 selective course copying |
| 28 | Medium | Extend teacher-controlled feedback drafting and add F28–F30 practice and question assistance |
| 29 | Future decision | Evaluate demand for TOEIC, TOEFL, other professional exams and commercial features before committing to any build |

### Speaking Transcriber sequence

Teacher-uploaded recordings and private previews are on staging. On 27 December 2026 the owner moved to Step 23B.1b before Listening after [PR #54](https://github.com/nglphucvinh/english-teaching-platform/pull/54) merged the [local benchmark](tools/pronunciation/README.md). [PR #59](https://github.com/nglphucvinh/english-teaching-platform/pull/59) merged the synthetic pause pilot on 28 December UTC. On 29 December 2026 the owner deployed [Step 23B.1d to Render staging](deploy/render.md#staging-results-for-pr-73) and confirmed the transcriber works. A [startup timeout on the PR #74 API](deploy/render.md#staging-results-for-pr-74) prompted [Step 23B.1d.2](deploy/render.md#staging-results-for-pr-75). The owner confirmed Azure pronunciation and automatic Groq feedback after the fix. New teacher uploads and direct Azure checks use the platform agreement. Groq drafts feedback and local Praat provides fallback pause timing. Paid features require a separate decision. The three-part Speaking simulator, formal attempt limits and teacher-controlled result release remain open.

| Phase | Deliverable | Decision |
| --- | --- | --- |
| 23A · Speaking Transcriber | Private teacher uploads, exercise questions, permission, playback, optional draft transcription, correction and teacher-scored practice estimates | Delivered through [PR #51](deploy/render.md#staging-results-for-pr-51) using F26 and Step 21 rubrics |
| 23B · Speaking feedback | F27 drafts a transcript, notes by question and comments on all four criteria after authorization. Groq feedback uses text, so the teacher checks pronunciation and pace against the recording. | Delivered through [PR #52](deploy/render.md#staging-results-for-pr-52). Teachers check, edit and approve feedback. Scores remain teacher-entered. |
| 23B.1a · Local benchmark (merged) | Compare OpenPronounce with and without the expected answer, Whisper Phoneme CTC with expected sounds and Praat for timing and pitch. | Run synthetic controls locally. Measure runtime, memory, false alarms and missed changes. Keep experimental results out of grades and student feedback. |
| [23B.1b · Public Static Space](tools/pronunciation/PILOT.md) | Host a free Hugging Face Static Space with Praat WebAssembly and generated tones. Keep the private Docker service as a fallback. | Compare browser output with pinned synthetic controls locally. Verify the public build, download size, latency, playback and absence of audio transfers. |
| [23B.1c · Azure Pronunciation Assessment](docs/azure-pronunciation.md) · Initial integration merged | Let teachers replay possible pronunciation issues in a learner clip of 1–180 seconds. Offer local Praat pause checks and manual listening if Azure is unavailable. | Use the platform agreement for teacher uploads and pronunciation checks. Send only the teacher-selected clip, cap usage and keep cues private. Verify F0 usage, longer speech, mobile support and redistribution terms before rollout. |
| [23B.1d · Detailed pronunciation assessment and AI-assisted feedback](docs/azure-pronunciation.md#detailed-assessment) · Deployed to staging | Show clip accuracy, fluency, words assessed, review count and timestamped word and sound evidence. Groq drafts editable practice advice. | Reuse private results by interval until release. The shared monthly budget replaces the three-check cap. Teachers decide what to add to Pronunciation and assign all IELTS bands. |
| [23B.1d.1 · Automatic IELTS feedback refinement after pronunciation assessment](docs/azure-pronunciation.md#automatic-ielts-feedback-refinement) · [API and frontend deployed](deploy/render.md#staging-results-for-pr-74) | Refine untouched Groq Pronunciation and Fluency and Coherence comments after a new check. Retain the original coherence advice and skip fluency when evidence is missing. | Protect teacher edits, offer replacements and allow undo per criterion. Leave vocabulary, grammar, scores and release under teacher control. |
| [23B.1d.2 · Speech runtime reliability](deploy/render.md#speech-runtime-reliability) · [Deployed in PR #75](deploy/render.md#staging-results-for-pr-75) | Retry slow offline FFmpeg checks once and identify missing dependencies in the logs. | Bound startup time. Keep Groq and local Praat available on failure. Verify Praat fallback on staging before tutor evaluation. |
| [23B.1d.3 · Teacher review of pronunciation examples](docs/azure-pronunciation.md#review-recognition-errors-before-sharing) · [Deployed in PR #78](deploy/render.md#staging-results-for-pr-78) | Let teachers replay every candidate, exclude or restore individual occurrences and optionally review before Groq coaching. | Save choices per private clip. Refresh suggestions without using more Azure quota. Preserve teacher edits, original measurements and teacher control of scores and release. |
| [Groq feedback reliability](docs/azure-pronunciation.md#if-groq-feedback-is-missing) · [PR #79 deployed](deploy/render.md#staging-results-for-pr-79) | Consider every included example, preserve valid comments and retry missing feedback once automatically. | Keep retries independent of Azure. Correlate failures using a random reference. |
| Feedback validation and [backend logging](deploy/render.md#backend-log-levels) · [PR #80 deployed](deploy/render.md#staging-results-for-pr-80) | Allow practice counts and durations. Keep scores and IELTS bands under teacher control. | Give Groq field-specific corrections on retry. Record fixed rejection reasons without retaining rejected text. |
| [Speaking review deletion](docs/speaking-transcriber.md#deleting-a-review) · [PR #84 deployed](deploy/render.md#staging-results-for-pr-84) | Let the active course teacher confirm deletion of a private or returned review. Identify the student and exercise and warn about loss of access. | Revoke access immediately and verify removal of the recording from private storage. Preserve homework and course grades. |
| [Teacher Tools](docs/speaking-transcriber.md#private-assessments-in-tools) · [PR #86 deployed](deploy/render.md#staging-results-for-pr-86) | Assess a Part 1, 2 or 3 recording without a course or student. Reuse transcription, pronunciation checks and teacher-entered practice bands. | Only the teacher who created the review can reopen, edit or delete it. Keep it out of student records. Writing Assessment remains **Coming soon**. |
| [Background pronunciation checks](deploy/render.md#staging-results-for-prs-88-to-92) · PRs #88–#90 | Select a whole recording or clip, track elapsed time and leave safely after acceptance. | Preserve fractional times and teacher edits. Reopen saved results without consuming more Azure quota. |
| [Speaking notifications](deploy/render.md#staging-results-for-prs-88-to-92) · PRs #91–#92 | Notify the owner of ready or failed Azure checks and Groq or OpenAI private previews in Tools and course reviews. | Keep separate Inbox preferences for assessments and previews. Show only the review title and status. Opening a failure must never resubmit audio. |
| [23B.1d.4 · AI-assisted overall feedback](docs/speaking-transcriber.md#update-overall-feedback) · [Deployed in PR #94](deploy/render.md#staging-results-for-pr-94) | In Tools and courses, offer a Groq update when any criterion changes. Keep the action available on demand. | Use the four current comments only. Preview, retry, keep or accept with one saved undo step. Preserve teacher control over marks and release. |
| [23B.1d.5a · Simple English](docs/speaking-transcriber.md#choose-the-feedback-style) · [Deployed in PR #96](deploy/render.md#staging-results-for-pr-96) | Let teachers request simple English (A2) for one Groq review. | Preserve original evidence, student wording, IELTS criteria and teacher scores. Never infer the choice from a band. |
| [23B.1d.5b · Change feedback style](docs/speaking-transcriber.md#change-a-saved-draft) · [Deployed in PR #96](deploy/render.md#staging-results-for-pr-96) | Preview a text-only rewrite and select individual changes or keep the draft. | Save one undo step privately and require fresh teacher approval before release. |
| [23B.1d.6a · Answer feedback](docs/speaking-transcriber.md#update-feedback-after-correcting-a-transcript) · [Deployed in PR #98](deploy/render.md#staging-results-for-pr-98) | Teachers can request a new note after editing or pasting an answer in either Groq workflow. | Keep, retry, apply or undo without changing other notes. |
| 23B.1d.6b · Batch feedback · [Deployed in PR #98](deploy/render.md#staging-results-for-pr-98) | Select changed answers and optionally others, then review one batch in the saved style. | Preserve skipped notes and reject stale suggestions. |
| 23B.1d.6c · IELTS comments · [Deployed in PR #98](deploy/render.md#staging-results-for-pr-98) | Use all nonempty answers for organization, vocabulary and grammar. Offer a separate goal from accepted comments. | Protect audio evidence, pacing, pronunciation and teacher scores. |
| 23B.1d.6d · Transcript history · [Deployed in PR #98](deploy/render.md#staging-results-for-pr-98) | Compare a pasted or typed correction with the original or saved starting version. | Restore and undo privately. Keep the original Whisper transcript and explicit sharing choice. |
| [23B.1d.7a · Private folders](docs/speaking-transcriber.md#organize-private-reviews) · [Deployed in PR #100](deploy/render.md#staging-results-for-pr-100) | Teachers can create and rename their own flat folders. All reviews includes Ungrouped. | Confirm counts and isolation from other teachers, courses and provider requests. |
| 23B.1d.7b · Move and Undo · [Deployed in PR #100](deploy/render.md#staging-results-for-pr-100) | File one or many reviews via a picker or drag to a folder or Ungrouped. | Restore mixed origins atomically. Reject stale or unauthorized changes. |
| 23B.1d.7c · Folder removal · [Deployed in PR #100](deploy/render.md#staging-results-for-pr-100) | Keep reviews by default. Require a separate permanent choice with the full count and loss warning. | Reject changed contents and block permanent deletion during processing. Reuse private audio cleanup. |
| 23B.1d.7d · Discovery and upload · [Deployed in PR #100](deploy/render.md#staging-results-for-pr-100) | Search by title or folder, filter by part, sort, then start a review in the selected folder. | [Test the deployed workflow](deploy/render.md#verify-private-review-folders) with touch and keyboard controls. |
| [23B.1d.8a · Whisper timing](docs/azure-pronunciation.md#compare-azure-and-whisper) · [Deployed in PR #103](deploy/render.md#staging-results-for-pr-103) | Keep bounded word timings from the original Groq preview. Compare against absolute Azure cue times. | Check nonzero clip offsets, repetitions, ambiguous boundaries, missing timings and private data cleanup. |
| [23B.1d.8b · Guided review](docs/azure-pronunciation.md#compare-azure-and-whisper) · [Deployed in PR #103](deploy/render.md#staging-results-for-pr-103) | Show possible recognition differences first with contextual playback and the full list one action away. | Preserve original indices, exclusions, teacher edits, transcript corrections and all four teacher-entered bands. |
| [23B.1d.8c · Sound details](docs/azure-pronunciation.md#inspect-sound-details) · [Deployed in PR #105](deploy/render.md#staging-results-for-pr-105) | Let the teacher inspect IPA accuracy and leading sound matches within a replay word. Keep wording differences first. | Handle ties and missing evidence. Preserve older assessments, teacher control and the existing coaching fields. No extra assessment request or automatic error label. |
| [23B.1d.9a–9e · Automatic Part 1 review](docs/speaking-transcriber.md#automatic-part-1-review) · [Deployed in PR #107](deploy/render.md#staging-results-for-pr-107) | Start the audio check and update feedback on save for new private Tools Part 1 Groq previews. Ask for a learner clip above three minutes. | Keep one private result, allow transcript and word corrections, reuse saved assessments, protect teacher wording and recover partial drafts. |
| 23B.1e · Tutor evaluation | Compare observations with teacher judgments across accents, devices, noise and spontaneous answers. | Ask learners to explain the advice and try the practice goal. Record false alarms, missed issues, review time and operating cost before a classroom decision. |
| 23C · Scoring pilot | Compare F33 and F34 with independent raters using consented audio | Private evaluation only, no automatic final grading |

### AI scope

- **Existing and planned enhancements.** F26 keeps optional speaking transcription and teacher review. F27 drafts feedback for the teacher. F28 offers grammar and spelling suggestions during practice. F29 explains vocabulary with examples. F30 drafts questions from authorized materials for teacher approval.
- **Controls.** Label generated suggestions, obtain consent where applicable, set usage and spending limits and keep core workflows usable with AI disabled. Teachers approve feedback and questions before release. Disable AI writing assistance during formal assessments and timed simulations.
- **Personalization.** F31 starts with transparent rules based on skill gaps and recent attempts in Step 24. A teacher can override a suggestion. No AI service is required.
- **Pilot only.** Step 23B.1 evaluates acoustic evidence for teacher review. F33 automated pronunciation scoring and F34 AI band estimates remain restricted to private 23C evaluation. Require independent validation and a separate release decision before learner use. F32 conversation practice remains deferred.
- **Excluded.** F35 automated final grading of Writing or Speaking. Objective answers can still use defined answer keys.

### Design references

[IELTS sample tasks](https://ielts.org/take-a-test/preparation-resources/sample-test-questions/academic-test) guide question formats. [IELTS Ready](https://takeielts.britishcouncil.org/prepare/ielts-ready), [TOEFL TestReady](https://www.ets.org/news/press-releases/introducing-toefl-testready-new-era-test-preparation.html) and the [TOEIC Test app](https://www.etsglobal.org/nc/en/content/toeic-test-application) inform diagnostics, targeted feedback and timed practice. [Moodle](https://docs.moodle.org/501/en/mod/quiz/attempt), [Canvas](https://community.instructure.com/en/instructure/kb/articles/664291) and [Microsoft Learn](https://learn.microsoft.com/en-us/training/support/plans) provide examples of recovery, reusable comments and milestones.

## 15. Confirmed Decisions and Remaining Questions

The product remains free, web-first and IELTS-focused for one tutor and adult learners. Support in-person teaching, optional Google Meet links and administrator-approved curriculum templates. Teachers may also create a blank course directly. AI previews require permission and teacher review. Any scores come from the teacher. Additional exams and commercial services require separate decisions.

Before building the relevant steps, decide draft retention and conflict handling, timed exam recovery and accommodations, content licensing, diagnostic calibration, notification defaults, recording retention and AI spending limits.

## 16. Approval Criteria

The roadmap is agreed for planning. Verify each step against its [acceptance checks](checklist.md#ielts-learning-roadmap), record the merged PR and distinguish simulated testing from live staging results. Production approval follows [Step 18](checklist.md#before-production). Step 29 requires a separate scope decision.

## 17. Technology Decision

Retain the existing Rust stack, responsive web client and private storage controls described in [project memory](PROJECT_STATUS.md#5-selected-technology). Reuse course permissions, version checks and assessment history across the new workflows. Keep exam-specific rules separate so future formats can be evaluated independently.
