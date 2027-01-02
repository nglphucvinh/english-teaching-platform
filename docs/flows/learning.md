# Learning, feedback and communication

[All flows](README.md) · [Previous · Classroom](classroom.md) · [Next · Staging](staging.md)

## 06 · Submitting and correcting homework

The teacher assigns work to the class or one enrolled student in an active course. The deadline determines when work is late. Students can still submit after it passes.

```mermaid
flowchart TD
    A["Teacher sets instructions and deadline"] --> B{"Speaking task?"}
    B -->|No| C["Student adds text, one file or both"]
    B -->|Yes| D["Student records or uploads audio"]
    C --> E["Student submits the attempt"]
    D --> E
    E --> F["Teacher writes feedback and may add a score"]
    F --> J["Add optional inline comments or practice scores"]
    J --> K{"Practice scores selected?"}
    K -->|Yes| L["Complete criteria and approve estimates"]
    L --> G{"Correction requested?"}
    K -->|No| G
    G -->|Yes| H["Student gets one more attempt"]
    H --> B
    G -->|No| I["Student reads the final feedback"]
```

**Corrections** [Inline comments](../../README.md#ielts-rubrics-and-feedback) stay on the reviewed attempt. Open **Compare with original** on a revision to see both versions.

**Drafts** Homework text and teacher comments save privately. Wait for **Last saved** before closing. Reattach files and recordings after reopening.

**Check** Each review is final for that attempt. A correction unlocks one more submission and preserves earlier work. Refresh assignments to see changes from the other session.

**Speaking** The teacher can play audio and return a reviewed transcript manually. Automatic transcription is off on staging. When enabled, it needs consent on each attempt and a teacher request. Students see only the transcript returned with feedback.

[Homework](../../README.md#assignments-and-feedback) · [Speaking](../../README.md#speaking-homework) · [Submission rules](../../backend/src/assignments.rs)

## 07 · Grading an assessment

The teacher prepares a paper in an active course. Publishing locks the paper and shares it with the class. A student can submit only once.

```mermaid
flowchart TD
    L["Copy a published question from the bank or write a new one"] --> A["Teacher saves and reviews a draft"]
    A --> B["Publish the assessment"]
    B --> C["Student answers and submits once"]
    C --> D["System scores objective questions"]
    D --> E{"Any rubric items?"}
    E -->|Yes| F["Grade pending until teacher scores the rubric"]
    F --> J{"Include IELTS practice estimates?"}
    J -->|Yes| K["Complete and approve selected tasks"]
    K --> G["Teacher returns the final grade"]
    J -->|No| G
    E -->|No| H["Automatic score is available"]
    G --> I["Student sees their result and skill totals"]
    H --> I
```

**Library versions** A [copied question](../../README.md#reuse-and-release) keeps its own key and scoring rules. The student sees the prompt and any public rubric. Explanations, keys and marking notes stay private after grading.

**Practice estimates** The teacher can open the submission from [Grading](../../README.md#personalized-dashboards-and-centralized-grading) and use [Writing or Speaking criteria](../../README.md#how-practice-estimates-work). The student sees approved estimates separately from course points.

**Check** A teacher may add feedback to an automatically scored paper. Answer keys remain private. Only graded submissions contribute to progress percentages.

**Before submission** [Private drafts](../../README.md#autosave-and-recovery) restore saved answers and feedback when the same authorized user reopens the work. For a timed paper, set individual extra minutes before the student starts. The clock continues through interruptions. The student must submit before expiry. Schedule the exam separately in the shared calendar.

[Grading guide](../../README.md#assessments-and-grades) · [Assessment rules](../../backend/src/assessments.rs)

## 08 · Tracking attendance and progress

A teacher or administrator schedules an event for the class or one active student. Scheduled and rescheduled events stay open. Each occurrence in a series has its own register.

```mermaid
flowchart TD
    A["Schedule a lesson, exam or activity"] --> B{"Occurrence status?"}
    B -->|Open| C["Wait or reschedule this occurrence"]
    C --> B
    B -->|Completed| D["Mark each eligible student"]
    B -->|Cancelled| E["Record who cancelled"]
    D --> F["Save attendance"]
    E --> F
    F --> G["Refresh the progress report"]
    H["Lesson check-offs, homework and grades"] --> G
    G --> I["Teacher sees class results. Students see their own"]
```

**Check** Attendance = (present + late) / (present + late + absent). Excused, cancelled and unmarked entries are excluded. A late student and an absent student give a class rate of 50%.

**Privacy** Teachers see lesson completion and course results. Students keep their personal vocabulary notes private. Assignment deadlines come from the assignments and appear automatically in the teacher and student calendars.

[Calendar](../../README.md#shared-calendar) · [Attendance](../../backend/src/attendance.rs) · [Report calculations](../../backend/src/progress.sql)

## 09 · Reporting a message

A teacher or student can act on a visible message. Blocking changes what the two participants see in that course. Reporting sends the selected message to an administrator.

```mermaid
flowchart TD
    A["Participant opens a message"] --> B{"Choose an action"}
    B -->|Block| C["Hide posts between the pair and stop private sends"]
    C --> D["Blocker can undo this in Settings"]
    B -->|Report| E["Participant submits a reason"]
    E --> F["Admin reviews the reported message"]
    F --> G{"Hide the message?"}
    G -->|Yes| H["Hide it for everyone and close its reports"]
    G -->|No| I["Dismiss this report and leave the message visible"]
```

**Check** Administrators can review the reported message, reason, course and participant emails. They cannot browse the rest of the conversation. Message and course notifications stay in the app.

**Audience** Teachers post announcements. Enrolled students can join discussions on published lessons. Private conversations and assignment comments have only the teacher and one student as participants.

**Inbox refresh** A visible tab normally checks about once a minute and pauses after three idle minutes. During an active private preview or pronunciation check, the teacher’s Inbox checks about every six seconds. Hidden tabs pause until you return. Choose **Refresh inbox** for an immediate update.

[Inbox and safety](../../README.md#messaging-and-notifications) · [Moderation rules](../../backend/src/communication.rs)

## 11 · Practice and timed mock sections

In [Step 23 part 1](../../deploy/render.md#staging-results-for-pr-50), a teacher publishes a Reading or Writing section from the question bank. Each learner has a private attempt history. The [formal assessment flow](#07--grading-an-assessment) stays separate.

```mermaid
flowchart TD
    A["Teacher publishes a fixed section and attempt limit"] --> B["Student starts with blank answers"]
    B --> C["Apply extra time if timed and reveal questions"]
    C --> D["Save answers, flags, notes, highlights and position"]
    D -->|Reload or reconnect| E{"Deadline reached?"}
    E -->|No| D
    D -->|Practice only| P["Pause and hide questions"]
    P -->|Resume with remaining time| D
    D -->|Submit or time runs out| F["Finalize last saved work"]
    E -->|Yes| F
    F --> G["Show own responses and any Reading total"]
    G --> H{"Practice or final mock attempt?"}
    H -->|Yes| I["Show Reading marks and student explanations"]
    H -->|No| J["Keep item review private"]
    I -->|Retry if allowed| B
    J -->|Try again| B
```

**Check** A lost connection leaves the clock running. The deadline applies even while the API sleeps. A retry preserves earlier results and never changes course grades. Writing is for self-review. Answer keys and private bank notes stay hidden.

[Practice guide](../../README.md#ielts-simulator-and-practice) · [Attempt rules](../../backend/src/practice.rs)

## 12 · Reviewing a recording from class

For [private assessments](../speaking-transcriber.md#private-assessments-in-tools), start in **Tools**. For a review that can go to an enrolled student, start in **Grading** or **Courses**. The [Speaking Transcriber](../../README.md#speaking-transcriber) keeps teacher drafts private. New teacher uploads use the platform agreement. Older pending requests still require student approval for the named provider and purpose. Withdrawal or a switch to manual work discards pending responses. For [automatic Part 1 reviews](../speaking-transcriber.md#automatic-part-1-review), teachers check the transcript and pronunciation examples after processing. For separate checks, they can [review words](../azure-pronunciation.md#review-recognition-errors-before-sharing) before or after Groq coaching.

### Automatic Part 1 review in Tools

```mermaid
flowchart TD
    Upload["New Part 1 Groq preview in Tools"] --> Clip{"Recording duration?"}
    Clip -->|Under 1 second| Replace["Choose a longer recording"]
    Replace --> Upload
    Clip -->|1 to 180 seconds| Full["Use whole recording or isolate learner speech"]
    Clip -->|Over 3 minutes| Select["Select 1–180 seconds now or defer"]
    Clip -->|Unknown| Later["Choose timestamps after saving"]
    Full --> Save["Save private preview and transcribe the full recording"]
    Select --> Save
    Later --> Save
    Save --> Chosen{"Clip selected?"}
    Chosen -->|No| Pick["Select learner speech in the saved review"]
    Pick --> Check["Check selected clip with Azure"]
    Chosen -->|Yes| Check
    Check --> Refine["Update fluency and pronunciation, then the overall goal"]
    Refine --> Verify["Check transcript and exclude or restore words"]
    Verify -->|Corrections| Update["Regenerate from saved evidence and keep teacher edits"]
    Update --> Verify
    Verify -->|Finished| Private["Enter practice bands if supported and keep the review private"]
```

If a step fails, reopen the partial draft and retry the indicated step. Reopening or regenerating from saved evidence uses no additional Azure seconds.

### Other Tools reviews and course reviews

```mermaid
flowchart TD
    T["Tools → Speaking Assessment"] --> U["Choose the part, optional folder, exercise and audio"]
    U --> B{"How should the review start?"}
    A["Course → Speaking"] --> V["Choose the student, exercise and recording"]
    V --> B
    B -->|Groq preview| AD["Choose standard or simple English for this review"]
    AD --> C["Process the recording in the background"]
    B -->|OpenAI preview| C
    B -->|Manual| M["Teacher writes the transcript and feedback"]
    C --> W["Check the review or reopen it from history or Inbox"]
    W -->|Failed| R{"Retry the preview?"}
    R -->|Yes| C
    R -->|No| M
    W -->|Ready| D{"Check pronunciation?"}
    M --> D
    D -->|Skip| G
    D -->|New check| E["Choose the whole recording or a learner-only clip of 1–180 seconds"]
    E --> F["Check with Azure"]
    F -->|Accepted| X["Stay or return later through history or Inbox"]
    F -->|Unavailable| P["Check pauses locally with Praat or listen manually"]
    X -->|Failed| Y{"Retry the check?"}
    Y -->|Yes| E
    Y -->|No| P
    P --> G
    X -->|Ready| AW{"Reliable wording differences?"}
    D -->|Saved clip| AW
    AW -->|Yes| AX["Compare Azure and original Whisper wording, then replay the phrase"]
    AW -->|No| AY["Replay the phrase and inspect optional private sound details"]
    AX --> AY
    AY --> H["Review all candidates and exclude or restore individual occurrences"]
    H -->|Groq| N["Generate or update feedback if needed"]
    H -->|Without Groq| O["Save any changes to word choices"]
    N --> G["Check the transcript and feedback against the recording"]
    O --> G
    G --> AH{"Correct a Groq transcript?"}
    AH -->|Edit or paste| AI["Compare with the recording and save or restore"]
    AI -->|Suggest update| AJ["Compare one answer or a batch with optional IELTS comments"]
    AJ --> AK["Keep current feedback, apply selected changes or undo"]
    AK --> AE
    AI -->|Manual feedback| AE
    AH -->|Skip or unavailable| AE{"Change the feedback style in a Groq draft?"}
    AE -->|Skip or unavailable| AA{"Request an overall suggestion from a Groq preview?"}
    AE -->|Change| AF["Preview rewritten comments and select changes"]
    AF -->|Keep current| AA
    AF -->|Apply| AG["Check the saved wording or undo"]
    AG --> AA
    AA -->|Skip or unavailable| I{"Enough evidence for all four scores?"}
    AA -->|Suggest update| AB["Compare with the current overall feedback"]
    AB -->|Try again| AA
    AB -->|Keep mine| I
    AB -->|Use suggestion| AC["Autosave and review the new wording or undo"]
    AC --> I
    I -->|Yes| J["Teacher enters scores"]
    J --> Q{"Where did the review start?"}
    I -->|No| Q
    Q -->|Tools| S["Keep in private review history"]
    S --> Folders["Search, filter or move reviews between folders and Ungrouped"]
    Folders --> DeleteFolder{"Delete a folder?"}
    DeleteFolder -->|Default| KeepReviews["Keep the reviews in Ungrouped"]
    DeleteFolder -->|Explicit permanent deletion| RemoveReviews["Recheck contents and processing before removing reviews and queuing audio cleanup"]
    Q -->|Course| K["Approve any estimate and choose whether to share corrected transcripts"]
    K --> L["Preview and return feedback to the selected student"]
```

[Private folders](../speaking-transcriber.md#organize-private-reviews) belong only to the teacher in Tools. Moving a review does not change its feedback, create an enrollment or restart a check.

**[Transcript updates](../speaking-transcriber.md#update-feedback-after-correcting-a-transcript)** An answer request uses the selected questions and saved transcripts. IELTS comments use all nonempty answers. Review organization, vocabulary and grammar separately from audio evidence. In automatic Part 1 reviews the overall update follows the criteria. For individual suggestions, request the goal after approving the criteria.

**[Feedback style](../speaking-transcriber.md#choose-the-feedback-style)** A rewrite uses the saved answer notes, criterion comments and overall text. It keeps transcripts and scoring unchanged.

**[Overall feedback](../speaking-transcriber.md#update-overall-feedback)** Only the four saved comments go to Groq. The teacher can request a suggestion after a pronunciation check or manual edits. An unaccepted suggestion stays in the open editor.

**Leaving the page** Wait for the preview to start or for **You can leave now** on an Azure check. The review and its history show progress inline. On another page, the owner can choose [**Open preview**](../speaking-transcriber.md#private-preview-notifications) or [**View results**](../azure-pronunciation.md#assessment-notifications). Dismissing a popup leaves the item unread in **Inbox → Notifications**. **Review and retry** opens the failure details. The teacher decides whether to retry.

**Check** Groq coaching runs automatically for eligible clips unless the teacher chooses to review the words first. Reopening a saved clip and updating feedback use no Azure seconds. An explicit recheck of an older truncated assessment consumes quota. Returning feedback clears private drafts, word choices and saved assessments. Course points stay unchanged.

**Deleting a review** In Tools, the owner can delete a review from **Private review history**. The active course teacher can [delete a draft or returned review](../speaking-transcriber.md#deleting-a-review) from the list. Confirmation removes access immediately. [R2 cleanup](../../deploy/render.md#staging-results-for-pr-84) follows a five-minute grace period. Speaking homework stays in Assignments.
