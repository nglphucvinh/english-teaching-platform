# Platform flowcharts

Start with the two account paths below. They meet when a teacher or administrator enrolls the student. Use the numbered maps to trace a decision or diagnose a missing result.

[Printable guide with a clickable index](../../output/pdf/platform-flowcharts.pdf) · Snapshot from 22 December 2026

## 01 · From signup to the first lesson

The teacher and student can set up their accounts in either order. Both paths must reach the roster before the student can open a lesson.

```mermaid
flowchart TD
    A["Admin invites a teacher"] --> B["Teacher sets a password and signs in"]
    C["Student signs up or admin creates their account"] --> D["Student can sign in"]
    B --> E["Teacher creates a draft course"]
    E --> F["Teacher or admin enrolls the student"]
    D --> F
    F --> G["Teacher publishes a lesson and activates the course"]
    G --> H["Student opens the lesson"]
    H --> I["Teacher assigns homework"]
    I --> J["Student submits work and gets feedback"]
```

**Check** Open staging in separate browser sessions for the teacher and student. Confirm the draft stays hidden until activation. Publication and activation can happen in either order.

[Two-account walkthrough](../../deploy/render.md#test-as-a-teacher-and-student) · [Milestone test](../../checklist.md#milestone-acceptance-test)

## Find a flow

| Map | Question | Track progress |
| --- | --- | --- |
| [02 · Teacher invitations](accounts.md#02--sending-a-teacher-invitation) | What happens if delivery fails? | [Step 7](../../checklist.md#step-7--account-management-and-admin-workspace) |
| [03 · Password setup](accounts.md#03--using-a-password-setup-link) | Why did the link stop working? | [Staging test](../../README.md#verify-delivery-on-staging) |
| [04 · Course creation](classroom.md#04--creating-a-course) | Does a teacher need an approved curriculum? | [Step 11](../../checklist.md#step-11--curriculum-proposals) |
| [05 · Lesson access](classroom.md#05--finding-a-missing-lesson) | Why is a class or lesson missing? | [Steps 8 to 10](../../checklist.md#step-8--course-lifecycle) and [22](../../checklist.md#step-22--questions-and-teaching-resources) |
| [06 · Homework](learning.md#06--submitting-and-correcting-homework) | When can a student try again? | [Steps 12](../../checklist.md#step-12--assignments), [16](../../checklist.md#step-16--speaking-homework-and-transcript-review) and [21](../../checklist.md#step-21--ielts-rubrics-and-feedback) |
| [07 · Grades](learning.md#07--grading-an-assessment) | Which scores need teacher review? | [Steps 14](../../checklist.md#step-14--assessment-and-grading), [20](../../checklist.md#step-20--personalized-dashboards-and-grading), [21](../../checklist.md#step-21--ielts-rubrics-and-feedback) and [22](../../checklist.md#step-22--questions-and-teaching-resources) |
| [08 · Attendance](learning.md#08--tracking-attendance-and-progress) | What counts toward attendance? | [Steps 13](../../checklist.md#step-13--shared-calendar) and [15](../../checklist.md#step-15--attendance-and-progress-reports) |
| [09 · Messages](learning.md#09--reporting-a-message) | Who can see a report or hide a message? | [Step 17](../../checklist.md#step-17--messaging-and-notifications) |
| [10 · Staging services](staging.md#10--tracing-a-staging-request) | Which requests reach Neon, R2 or Resend? | [Step 18](../../checklist.md#step-18--production-deployment) · [Idle checks](../../deploy/render.md#check-idle-usage) |
| [11 · Practice and timed mocks](learning.md#11--practice-and-timed-mock-sections) | What happens when time runs out or a student retries? | [Step 23](../../checklist.md#step-23--ielts-simulator-and-practice) |
| [12 · Speaking Transcriber](learning.md#12--reviewing-a-recording-from-class) | When should a teacher use Tools or a course, and how can they return to a result? | [Step 23B](../../checklist.md#step-23b--speaking-feedback) and [notifications](../../checklist.md#background-speaking-reviews-and-notifications) |

## Keep the maps current

Edit the relevant Mermaid block when a workflow changes. GitHub renders these files directly. Record test results in the [checklist](../../checklist.md) and deployment decisions in [project memory](../../PROJECT_STATUS.md). Keep credentials, real student details and setup links out of diagrams.
