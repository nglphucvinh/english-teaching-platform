# Business Requirements Document (BRD)

## English Teaching Platform

**Document status:** Initial draft  
**Version:** 0.1  
**Prepared for:** Product discovery and MVP planning  
**Date:** 19 December 2026

## Confirmed Product Direction

The initial product is intended for one English tutor and their adult students. It will be a free, web-based platform focused on IELTS learning, including courses, exams, and mock exams. The first phase will support offline/in-person teaching and help the tutor and students track scheduled activities through a shared calendar. Current one-to-one online lessons may continue to use Google Meet, but built-in live classes are not part of the MVP.

The tutor may propose course content and lesson plans. The platform administrator can review successful proposals and convert them into approved curricula for future students. AI will initially be limited to helping transcribe student speaking homework.

**Technology direction:** The platform will use a full-Rust implementation. The web interface and backend services should be built with Rust-based technologies, with PostgreSQL as the primary database. A Rust web framework such as Leptos may be used for the frontend and Axum for backend APIs, subject to technical validation during implementation.

## 1. Executive Summary

The English Teaching Platform will provide a shared digital workspace for English teachers, students, administrators, and optionally parents. It will support lesson delivery, course management, assignments, communication, assessment, and progress tracking in one system.

The first release should prioritize teacher-led learning workflows and measurable student progress. Advanced capabilities such as AI tutoring, pronunciation analysis, and a teacher marketplace should be considered for later phases.

## 2. Business Objectives

The platform should:

1. Make English teaching easier to plan, deliver, and manage.
2. Give students a structured learning journey with clear next steps.
3. Improve communication between teachers and students.
4. Track learning activity, assessment results, and English-skill progress.
5. Reduce manual administration for teachers and school administrators.
6. Support individual tutoring, group classes, online learning, and blended learning.
7. Establish a scalable foundation for paid courses, subscriptions, and tutoring services.

## 3. Product Vision

Create a practical English learning environment where teachers can teach efficiently and students can learn consistently, receive useful feedback, and clearly measure their improvement.

**Proposed value proposition:**

> A complete workspace for English teachers to manage teaching and for students to learn, practice, and measure their progress.

## 4. Target Users and Stakeholders

### 4.1 Students

Students are adults preparing for IELTS. They may be studying for a specific target band score and need structured courses, practice, exams, and mock exams.

Their main needs are to:

- Find an appropriate course or teacher.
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

Administrators manage platform operations, users, courses, content, payments, support, and reporting.

### 4.4 Parents or Guardians

For children’s learning, parents or guardians may monitor attendance, assignments, results, teacher feedback, and overall progress.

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
- Enrollment, scheduling, and payment processes are disconnected.

## 6. Product Scope

### 6.1 User accounts and profiles

The platform shall allow users to:

- Register and log in using email, phone, or supported social login.
- Select or receive a role: student, teacher, parent, or administrator.
- Create and edit a personal profile.
- Manage password, account security, and notification preferences.
- Upload a profile photo.

Student profiles should support English level, learning goals, target outcomes, interests, and areas for improvement.

Teacher profiles should support teaching experience, certifications, specializations, availability, biography, and optional introduction media.

### 6.2 Placement testing and IELTS level assessment

Students should be able to complete an initial assessment covering IELTS-related reading, listening, writing, and speaking skills. The system should produce an indicative result and recommend a suitable course, learning path, or target band progression.

The first version should use IELTS band scores and IELTS skill categories. Support for CEFR, TOEIC, or other standards may be added in the future if the platform expands beyond IELTS.

### 6.3 Course and class management

Teachers and administrators shall be able to:

- Create courses and classes.
- Define level, objectives, duration, schedule, and class size.
- Support one-to-one and group classes.
- Enroll or remove students.
- Manage class status: upcoming, active, completed, cancelled, or archived.
- Duplicate course and lesson structures.

Each course should include a description, learning objectives, lesson count, required materials, assessment criteria, and optional pricing.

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

### 6.8 Speaking homework and transcription assistance

Students should be able to record or upload speaking homework, listen to their own recordings, and submit audio files to the teacher. Teachers should be able to listen to submissions, add comments, and review an automatically generated transcript.

The MVP may use AI to generate a draft transcript of a student’s speaking submission. Teachers must be able to correct the transcript and should remain responsible for the final feedback and evaluation. Pronunciation scoring, fluency analysis, automated band scoring, and AI conversation practice are future features.

### 6.9 Assessment and grading

The platform shall support quizzes, mid-course assessments, final assessments, teacher-created tests, automatic scoring for objective questions, and manual scoring for writing and speaking.

Teachers should be able to use rubrics and configure assessment categories such as grammar, vocabulary, listening, reading, speaking, writing, participation, and homework completion.

Students should be able to view results, feedback, grade history, and certificates of completion where applicable.

### 6.10 Progress tracking and dashboards

The student dashboard should display:

- Course and lesson progress.
- Assignment status and scores.
- Attendance.
- Quiz results.
- Skill performance.
- Vocabulary learned.
- Teacher feedback.
- Current and target English levels.

The teacher dashboard should display:

- Individual student progress.
- Class performance and averages.
- Attendance trends.
- Assignment completion.
- Common mistakes.
- Weak skills.
- Students who may be falling behind.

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
2. Complete a placement test or enter an existing level.
3. Receive a recommended course or learning path.
4. Enroll in a course or join a class.
5. Attend lessons and access materials.
6. Complete practice and homework.
7. Receive teacher feedback.
8. Review progress and weak areas.
9. Complete assessments.
10. Receive a certificate or recommendation for the next course.

### 7.2 Teacher journey

1. Create a teacher profile.
2. Define availability.
3. Create or select a course.
4. Schedule classes and enroll students.
5. Prepare and deliver lessons.
6. Assign homework and practice.
7. Review submissions and provide feedback.
8. Track student and class performance.
9. Send progress updates or reports.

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
4. The approved curriculum is published for enrollment or reuse.
5. The teacher delivers the curriculum and updates lessons based on student needs.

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

The following features should be considered later unless business validation requires them immediately:

- Built-in video-conferencing infrastructure.
- AI conversation tutor.
- AI pronunciation scoring, automated writing evaluation, and automated IELTS band scoring.
- Teacher marketplace.
- Advanced subscriptions and payout management.
- Mobile applications.
- Parent portal.
- Gamification and leaderboards.
- Corporate learning portals.
- Offline content downloads.
- Advanced certificates and certificate verification.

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
- Additional controls for children’s accounts.
- User control over recordings and personal information.
- Appropriate retention and deletion policies.

### Usability and accessibility

- Responsive design for desktop, tablet, and mobile browsers.
- Simple navigation for users with different technical abilities.
- Clear error messages and system feedback.
- Support for accessible text, color contrast, labels, and keyboard navigation.

### Reliability and scalability

- Regular data backups.
- Error logging and service monitoring.
- Recovery procedures for failed uploads or interrupted submissions.
- Architecture that can scale from individual tutors to schools or a marketplace.

## 11. Business Rules

- Teachers may only access classes and students assigned to them.
- Students may only access courses and materials in which they are enrolled or explicitly granted access.
- Assignment submissions should retain a history of previous attempts.
- Only authorized users may view recordings and student performance data.
- Assessment results should follow the configured grading rules and rubric.
- Deleted users, courses, and classes should be archived where practical instead of permanently removed.
- Parents may only access information for children linked to their accounts.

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

## 14. Recommended Delivery Phases

### Phase 1: Core learning management MVP

- Accounts and role-based access.
- Profiles.
- Courses, classes, and enrollment.
- Lessons and content.
- Assignments and feedback.
- Basic quizzes, grading, attendance, and dashboards.
- IELTS exams and mock exams.
- Calendar and scheduling.
- Google Meet links for current one-to-one online lessons.
- AI-assisted transcription for speaking homework.
- Teacher curriculum proposals and administrator approval.

### Phase 2: Engagement and operational growth

- Built-in or deeper live-class integration, if required.
- Advanced scheduling improvements.
- Notifications and reminders.
- Progress reports.
- Content library.
- Payments and subscriptions research and implementation.
- Parent dashboard where relevant.

### Phase 3: Personalization and intelligence

- AI conversation practice.
- Pronunciation and writing assistance.
- Personalized learning paths.
- Advanced analytics.
- Gamification.
- Mobile applications.
- Teacher marketplace and corporate learning features.

## 15. Confirmed Decisions and Remaining Questions

The following decisions are confirmed for the current product direction:

1. **Target audience:** One independent tutor and their students initially.
2. **Learners:** Adults preparing for IELTS through structured courses, exams, and mock exams.
3. **Platform:** Web-only for the MVP; mobile support may be added later.
4. **Teaching mode:** Offline/in-person teaching support first. Built-in live classes are deferred. Google Meet links may be attached to current one-to-one lessons.
5. **Business model:** Free for the first version. Paid and subscription models will be researched later.
6. **Curriculum:** Teacher proposals can be reviewed and approved by an administrator as reusable curricula.
7. **AI:** Limited MVP use for transcribing student speaking homework.
8. **Parents:** No parent access in the first release; possible future feature.
9. **Measurement framework:** IELTS band scores and IELTS skill categories initially; other standards may be supported later.

Remaining product decisions concern implementation details, including the specific calendar experience, exam question formats, transcript provider, data retention policy for audio, and the approval workflow for curriculum versions.

## 16. Approval Criteria

This BRD can be considered ready for detailed product planning when stakeholders agree on:

- Primary user segment and learner type.
- IELTS assessment and mock-exam approach.
- MVP scope and web-first delivery.
- Calendar and offline-teaching workflow.
- Speaking-homework transcription approach.
- Curriculum proposal and approval workflow.
- First-release success metrics.

## 17. Technology Decision

The selected implementation direction is **Full Rust**.

### Initial technology expectations

- Rust for frontend and backend application code.
- Leptos or another suitable Rust web framework for the web interface.
- Axum or another suitable Rust HTTP framework for backend APIs and services.
- PostgreSQL for relational application data.
- Rust-compatible authentication and file-storage integrations.
- OpenAI API integration for speaking-homework transcription.
- Web-first delivery for the MVP.

The exact Rust framework and deployment approach should be confirmed during technical design and proof-of-concept work. The product requirements remain independent of specific framework choices.
