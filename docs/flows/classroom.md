# Classroom setup and access

[All flows](README.md) · [Previous · Accounts](accounts.md) · [Next · Learning](learning.md)

## 04 · Creating a course

In the [teacher workspace](../../README.md#teacher-and-student-workspaces), choose **Courses → New course** to start from scratch or **Resources → Curricula** (**Curricula** on Step 21 staging) to copy a published curriculum. A teacher who wants to share a new template first sends a proposal to an administrator.

```mermaid
flowchart TD
    A{"Starting point?"}
    A -->|Blank| B["Teacher creates a draft course"]
    A -->|New proposal| C["Teacher submits a curriculum"]
    C --> D{"Admin approves?"}
    D -->|No| E["Teacher revises using admin feedback"]
    E --> C
    D -->|Yes| F["Admin publishes the approved snapshot"]
    F --> G["Teacher copies a published curriculum"]
    A -->|Existing template| G
    G --> B
    B --> H["Edit draft lessons and attach materials"]
    H --> I["Publish lessons and activate the course"]
    J["Teacher publishes a library resource for reuse"] --> K["Attach the selected version to a draft lesson"]
    K --> H
```

**Check** Approval and publication are separate actions. A copied course has its own draft lessons. Changing the course leaves the published template and other classes intact.

**Step 22 locally** [Teaching resources](../../README.md#teaching-resources) keeps the library private to its owner. A lesson displays the attached version even if the teacher later edits the library item.

**Roster** Open a course, choose **Students**, enter the exact email of an active student and select **Enroll student**. Teachers manage their own courses. Administrators can enroll students across courses. Both can enroll in a draft or active course.

[Curriculum review](../../README.md#curriculum-proposals) · [Course actions](../../backend/src/courses.rs) · [Curriculum logic](../../backend/src/curricula.rs)

## 05 · Finding a missing lesson

Start with a signed-in student. Save unfinished work, reload the page and clear any search or status filters in **My courses**. Open the course title to see **Lessons**. If the course or lesson is missing, check the roster, the course and the lesson in that order.

```mermaid
flowchart TD
    A["Student refreshes the course list"] --> B{"Active enrollment?"}
    B -->|No| C["Course hidden. Check the roster and email"]
    B -->|Yes| D{"Course status?"}
    D -->|Draft or archived| E["Course hidden. Only a draft can be activated"]
    D -->|Active or completed| F{"Lesson published?"}
    F -->|No| G["Lesson hidden. Check the teacher view"]
    F -->|Yes| H["Student opens the lesson and its files"]
```

**Check** Completed courses are read-only for students. Removing enrollment or archiving a course blocks new requests. Returning one lesson to draft hides that lesson and its files.

**Recovery** On an active course, remove a paused or completed enrollment before enrolling the student again. An archived course stays archived. A file already downloaded remains on the student's device.

[Enrollment guide](../../README.md#student-enrollment) · [Roster rules](../../backend/src/enrollments.rs) · [Lesson rules](../../backend/src/lessons.rs)
