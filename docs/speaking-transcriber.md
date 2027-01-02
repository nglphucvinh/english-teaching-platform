# Speaking transcriber for teachers

**[Automatic Part 1 review](#automatic-part-1-review), [guided pronunciation review](azure-pronunciation.md#compare-azure-and-whisper) with [private sound details](../deploy/render.md#staging-results-for-pr-105), [private review folders](#organize-private-reviews), [transcript updates](#update-feedback-after-correcting-a-transcript) and [simple English rewrites](#choose-the-feedback-style) are on Render staging · 2 January 2027.** Choose **Tools** for a private assessment. Choose **Grading** or **Courses** when an enrolled student should receive feedback. See the [phased roadmap](../BRD.md#speaking-transcriber-sequence).

## Private assessments in Tools

Choose **Tools → Speaking Assessment** to grade a recording without a course or student account. Select **Speaking Part 1**, **Part 2** or **Part 3**. Add an exercise title, the questions or cue card and one recording. Writing Assessment is marked **Coming soon**.

**Save private preview** sends the recording and questions to the configured speech provider. Choose **Manual review** to enter the transcript and feedback yourself. New [Part 1 Groq previews](#automatic-part-1-review) include an automatic pronunciation check when a clip is selected. Other reviews keep the separate check. Teachers enter all practice bands. Only the teacher who created the assessment can access it. There is no student notification, release action or grade entry.

Edits save automatically. Choose **View saved review** to read the transcript alongside your notes and scores. **Assess another recording** returns to the part picker. Reopen or delete a review from **Private review history** on that screen.

## Automatic Part 1 review

**[Live on Render staging in PR #107](../deploy/render.md#staging-results-for-pr-107)** · Use synthetic speech for the [live provider walkthrough](../deploy/render.md#verify-automatic-part-1-review).

For a new **Tools → Speaking Assessment → Speaking Part 1** review, choose **Groq · Private preview**. This workflow starts only when you choose **Save private preview**. Saving can incur Groq and Azure charges.

1. Upload a recording. For 1 second through 3 minutes inclusive, the entire recording is selected. If an examiner also speaks, choose **Select timestamps** and listen to a section containing only the learner.
2. Above 3 minutes, choose **Select timestamps** in the dialog or **Choose after saving**. Select 1–180 seconds. If the duration is unknown, choose after saving. Groq transcribes the full recording either way. Azure waits for a selection and checks only that section.
3. Choose **Save private preview**. Once the screen says **You can leave now**, the server can finish without your browser. Groq drafts the transcript and notes. Azure checks the selected speech. Groq updates pronunciation and the pace component of fluency, retains the transcript evidence for coherence and writes the overall goal from all four criterion comments. Reopen from **Private review history** or your private Inbox notification.
4. Under **Check transcript**, play or seek through the recording and correct each answer. Open **Answer note and transcript tools** to mark a playback time, paste text or edit the answer note. In **Pronunciation**, replay uncertain words and choose **Exclude** or **Restore**. These choices save with your draft and affect coaching only. Open **Azure assessment details** for the original clip scores.
5. Read the four comments and overall goal under **IELTS feedback**. Choose **Edit** to change the wording and **Done** to return to reading. Changes autosave. **Review options and original transcript** contains the original transcript and individual feedback updates.
6. Choose **Regenerate feedback** after transcript or word corrections. The review reuses the saved Azure result, updates affected comments and then refreshes the overall goal. It keeps wording you have edited. Use the individual controls to compare suggestions or undo a change. Check all feedback yourself and enter any practice bands manually.

If a step fails, reopen the saved draft and retry the indicated step. Initial transcript-only comments are provisional until the audio check and overall update finish. A new clip or an unsuccessful audio check with no saved evidence can use Azure quota. Reopening, correcting text and retrying feedback from a saved clip do not send more audio. The existing daily Groq suggestion limit applies to transcript and overall updates. If a validated suggestion was saved before an interruption, retrying the same step on the unchanged draft reuses it without spending another suggestion. A request that timed out before its response was saved may still count. If the API restarts during processing after transcription, the partial draft becomes available within ten minutes.

Existing reviews, manual and OpenAI reviews, Parts 2 and 3 and course reviews keep their [separate pronunciation controls](azure-pronunciation.md#teacher-workflow).

## Organize private reviews

**Steps 23B.1d.7a–7d · [Deployed on Render staging in PR #100](../deploy/render.md#staging-results-for-pr-100)**

1. Open **Tools → Speaking Assessment → Private review history**. **All reviews** shows every part, newest first. Existing reviews start in **Ungrouped**. Choose **New folder** and enter a short label such as Phuoc. Each teacher has a separate set of folders. Names must be unique ignoring case, 1–60 characters after trimming, and different from the two built-in views.
2. Select a folder to see its reviews. On a phone, use **View folder**. Search titles and folder names within the current view, filter by part or sort by date or title. Clear filters by choosing another folder. Open a review and return to the same view. For a name change use **Folder actions (•••) → Rename folder**.
3. Start Part 1, 2 or 3. **Folder (optional)** defaults to the selected folder, or **Ungrouped** from either built-in view. Change it or create a folder here without losing your recording or answers. A review belongs to one folder at most. A folder name is private organizational information. It creates no student account and is never added to speech or coaching requests. Keep identifying details out of provider inputs.
4. Choose **Move**, or tick several reviews and choose **Move selected**. Choose an existing destination or enter a new name and choose **Create folder and move**. On desktop you can also drag a grip onto a highlighted folder or **Ungrouped**. Dropping on blank space or **All reviews** cancels. **Undo** restores the previous locations, including a selection from different folders. Moves leave the recording, draft, review date and provider work unchanged.
5. For **Folder actions (•••) → Delete folder**, check the whole folder count, including reviews hidden by filters. **Keep all reviews** is selected by default. **Delete folder only** moves the reviews to **Ungrouped**. To erase them, explicitly choose **Delete the folder and all reviews** and confirm the red button showing the number of reviews. This permanently deletes their recordings, transcripts, feedback, scores and pronunciation checks. There is no Undo for deletion. Cancel or press Escape to back out.

If you opened Tools before the deployment, reload the page to see the folder controls. If another tab changes a folder or moves a review, choose **Refresh history** and check its current location before deleting. Wait until processing finishes and refresh before deleting a folder with its contents. You can still remove just the folder during processing. Recording cleanup follows the [same rules as single deletion](#deleting-a-review).

## Current teacher workflow

For a course review, sign in as a teacher and use either route.

- **Grading → Speaking transcriber** — Select a course and choose **Open transcriber**.
- **Courses → your course → Speaking** — Open the transcriber directly in the course.

Choose **Open review** to continue an existing review. For a new recording, choose **New speaking review**, select one learner, upload the audio and enter the exercise. **Save private preview** starts processing immediately under the existing platform agreement. Teachers can also choose manual review.

For optional pronunciation coaching, choose **Load recording** and open **Pronunciation · Private listening checks**. Select the learner’s answer. Tick **Review words before sending examples to Groq** if you want to listen first, then choose **Check with Azure**. When [**Wording differs**](azure-pronunciation.md#compare-azure-and-whisper) appears, review possible recognition mistakes first. **All** shows the full list. Use the play button to hear the phrase. Expand a word and open [**Sound details**](azure-pronunciation.md#inspect-sound-details) to inspect individual sounds. Choosing a sound is private and leaves the draft unchanged. Exclusions affect coaching only. [Correct transcripts separately](#update-feedback-after-correcting-a-transcript).

The backend prefers Groq when configured and supports explicit OpenAI selection. Previews stay tied to the named provider. Older [Step 23A](../deploy/render.md#staging-results-for-pr-51) transcription permissions do not cover feedback. [Speaking homework](../README.md#speaking-homework) remains separate.

The teacher sees each answer with its transcript and note, then four criterion comments and a practice goal. The teacher listens, corrects the draft and checks it before release. If a correction changes the meaning or grammar, revisit the related comments. Editing does not send the recording again. Scores remain optional and teacher-entered. The student sees only what the teacher returns, plus the recording and questions shared for any permission request.

## Choose the feedback style

**Available on [Render staging](../deploy/render.md#staging-results-for-pr-96)** · Use synthetic recordings for the [teacher walkthrough](../deploy/render.md#verify-feedback-style).

In **Tools → Speaking Assessment** or a course, choose **Groq · Private preview** under **Prepare feedback**. Standard English is the default for each new review. Tick **Use simple English for feedback (A2)** to request everyday words, short sentences, clear examples and one manageable practice goal. Open **See an example** and try the checkbox before saving. The example changes on your device without using Groq.

- **Standard English** — Expand your answer by giving a reason for your preference. For example, “I like jeans because they are comfortable.”
- **Simple English (A2)** — Say what you like. Then say why. Try “I like jeans because they are comfortable.”

Choose the wording that helps this learner. No score selects it automatically. The choice applies to answer notes, the four IELTS comments, overall feedback, later pronunciation and pacing advice, and retries. The transcript keeps the learner’s own words and mistakes. Questions, recording, timing and scores stay unchanged. Students never see a style label. Check that the advice is accurate and that the learner can follow the practice instructions.

### Change a saved draft

1. Open a ready Groq draft. Finish any pronunciation check, save or discard word choices and add or dismiss a pending practice note. Wait for the draft to save.
2. Beside **Feedback style**, choose **Change**. Pick **Standard English** or **Simple English (A2)**. Remove identifying details from your comments before requesting a rewrite.
3. Choose **Preview rewritten feedback**. This sends Groq the saved answer notes, four comments and overall feedback, including teacher edits. No recording, transcript, scores or private history are attached. A preview may incur a Groq charge. The app does not run Azure again.
4. Compare the changed fields. Each starts unchecked. Pick individual rewrites or **Select all changes**, then **Apply selected feedback**. **Keep current feedback** dismisses the preview without changing the draft. Leaving, editing or starting another check discards a pending preview.
5. The selected style applies to future suggestions. Unticked text stays as written. After a rewrite, new pronunciation checks offer replacements for review. **Undo feedback rewrite** restores the previous wording and style, even after reopening, until a subsequent draft text edit. Applying or undoing clears approval and transcript sharing. Check the recording again before returning a course review.

Manual reviews and OpenAI previews do not show these controls. If a request fails, your draft remains editable. Rewrite previews share the [daily allowance for overall suggestions](#update-overall-feedback).

## Update feedback after correcting a transcript

**Steps 23B.1d.6a–6d · [Deployed in PR #98](../deploy/render.md#staging-results-for-pr-98)** · The [teacher walkthrough](../deploy/render.md#verify-transcript-updates) with live Groq is still pending.

In a ready Groq draft in **Tools → Speaking Assessment** or **Course → Speaking Transcriber**, listen to the answer first. A student's written version may be more polished than their speech. Correct what the recognizer misheard and keep spoken grammar mistakes, repetitions and hesitations. Remove identifying details before requesting suggestions.

1. Edit directly or choose **Paste transcript** under the answer. Check the replacement and choose **Replace transcript** or **Cancel**. The paste box is temporary until you replace the text. **View original transcript** shows the answer from the initial preview. Older edited drafts show **View saved version** instead. **Restore this version** and **Undo transcript change** affect only that answer. The full **Original Whisper transcript** stays intact.
2. Wait for autosave. **Transcript changed** means the current text differs from the last version considered for that answer. Returning to that text clears the reminder. Editing and saving alone make no Groq calls.
3. For one answer, choose **Suggest update** beside **Feedback on this answer**. Compare the current note with the proposed wording. Choose **Use suggestion**, **Keep mine** or **Try again**. Keeping the note acknowledges the correction. You can also request a suggestion when the transcript looks unchanged.
4. For several changes, choose **Review feedback updates** under **Original Whisper transcript**. Changed, nonempty answers start selected. Add or remove answers and optionally include organization, lexical resource or grammar. Choose **Preview feedback updates**. Each proposal starts unchecked. Choose individual updates or **Select all updates**, then **Apply selected updates**. Skipped answers keep their reminders. **Keep current feedback** clears reminders only for answer notes shown in the comparison. If you request only IELTS comments, **Keep current IELTS comments** leaves all answer reminders in place. The other transcripts provide context for IELTS comments.
5. Check the four IELTS comments. **Review overall feedback next** takes you to the [practice goal](#update-overall-feedback) after your choices. Request that suggestion separately once the approved comments have saved. This avoids basing the goal on discarded wording.
6. Review any accepted updates or undo them beside the field, even after reopening. Check the recording, scoring and sharing choices again before returning a course review. Only the current transcripts you explicitly share go to the student.

Groq receives the saved question and transcript for each selected answer. Selecting an IELTS comment includes **all nonempty answers** for context. A batch uses one request in the review's current feedback style. Suggestions can incur charges. There is no new recording upload, transcription or Azure check. Pronunciation, timestamps, word exclusions and scores stay unchanged. Organization feedback preserves known pacing advice. For a manually edited or rewritten fluency comment, the comparison shows new advice appended to the existing text. Remove any repetition before release.

If an update fails, retry or continue editing. Changes in the draft dismiss the comparison. A new request always uses a saved revision. Suggestions, comparison history and undo details stay private. Manual and OpenAI drafts do not offer Groq updates.

## Update overall feedback

New [automatic Part 1 reviews](#automatic-part-1-review) already include the overall update when processing finishes. To request an individual suggestion in **Tools** or a course, open an authorized Groq preview. Review the four IELTS comments first. If you have just checked pronunciation, apply any suggested replacements you want to use. The reminder beside **Overall feedback** appears when the comments change. You can also request a new suggestion without running a pronunciation check.

1. Complete all four comments and wait for autosave. Choose **Suggest update** beside the overall comment, or **Suggest feedback** if it is empty.
2. Compare the **AI suggestion** with your original. Check that the strength, priorities and practice goal match what you heard. **Try again** requests another version. **Keep mine** dismisses the suggestion and clears the reminder for those comments.
3. Choose **Use suggestion** to replace only the overall text. Wait for **Last saved**. **Undo overall feedback update** restores the previous wording even after reopening the draft. Typing in the overall field clears this undo step.
4. In a course, check the review again before previewing and returning feedback. Tools reviews stay private.

Overall suggestions, style rewrites and transcript updates share **10 requests per review per UTC day**. Each new request for these updates counts, including failed calls. Applying a saved automatic suggestion after an interruption uses no additional request. After reaching it, keep editing manually or reopen the review after midnight UTC.

Each overall request sends Groq the four saved comments. Remove identifying details from them first. The app does not attach the audio, transcript, previous overall text or scores. There is no Azure charge for this action. Editing a comment or the overall field discards a pending suggestion. Leaving the editor discards an unaccepted individual suggestion. An automatic Part 1 run continues on the server. If generation fails, use **Retry** or continue writing. Manual reviews, OpenAI previews and withdrawn permissions do not enable this action.

## Private preview notifications

After **Save private preview** starts processing, you can leave the review. The owning teacher can receive a private preview notification in Tools and course reviews.

For [automatic Part 1 reviews](#automatic-part-1-review), the preview includes the audio check. Expect one result per run. **Transcript ready · Select learner audio** means the clip is still needed. **Partial draft · Review and retry** opens saved work after a failed step. **Review your saved comments** means the update preserved your edits.

- Choose **Open preview** to read the saved draft. **Review and retry** opens a failed preview. You can continue manually or confirm a retry when available. Opening the notification never sends the recording again.
- If you stay in the review or its history, the status updates there. On another page, recent results appear in a dismissible notification. **View notifications** opens the Inbox when several results arrive together.
- Dismissing a popup leaves its Inbox item unread. Viewing the draft or failure marks it read. After closing the tab, return to **Inbox → Notifications**. The latest preview attempt stays listed for up to 30 days. Only results from the last ten minutes can trigger a popup.
- Turn **Private preview processing** off under **Inbox → Settings** to hide preview notifications and their unread count. Separate pronunciation checks have their own setting.

Notifications contain the review title and status. Audio, transcripts and feedback stay in the review. A retry replaces the prior attempt. Cancellation, deletion, returning feedback or losing access removes the notification. Manual reviews and older permission requests do not create private preview notifications.

## Deleting a review

In **Private review history**, choose **More review actions (•••) → Delete** and check the exercise, part and date. In an active course, choose **Delete** beside **Open review** and check the exercise and student.

Choose **Cancel** or press **Escape** to keep the review. The red **Delete** button permanently removes the review, transcript, pronunciation checks and feedback. If another tab changed the review, choose **Refresh history** in Tools or **Refresh speaking** in the course before confirming again.

Students immediately lose access to returned feedback and playback. Speaking homework in Assignments and course grades stay unchanged. The audio may still appear in R2 during the [five-minute grace period](../deploy/render.md#staging-results-for-pr-84). The platform then removes it automatically and retries if it cannot verify removal.

## Example review

**Exercise 5 · Speaking Part 1 · Fashion**

The responses below are invented to show how the review works. No student recording was supplied.

| Question | Corrected transcript | Teacher feedback |
| --- | --- | --- |
| Are you interested in fashion? | “A little. I follow a few designers because I like how they mix colours.” | Direct answer with a reason. Keep the example about colour. |
| What kind of clothes do you usually wear? | “I usually wear a jeans and a T-shirt.” | The clothes are clear. Try “jeans” or “a pair of jeans”. Add when you wear them. |

Keep coverage separate from the rubric. A short answer can address the question. If the second answer is missing, flag it for review and suggest another recording. If the audio is unclear, mark it **uncertain** and let the teacher listen before identifying an error.

| Speaking criterion | Evidence to show | Teacher review |
| --- | --- | --- |
| Fluency and coherence | Links between ideas in the transcript. Pace, pauses and repairs in playback. | Teacher listens and scores. |
| Lexical resource | Specific wording such as “mix colours”, range and appropriate use. | Teacher checks the words against the recording. |
| Grammatical range and accuracy | Examples such as the reason clause and the article before “jeans”. | Teacher verifies the phrase was spoken before marking it. |
| Pronunciation | A replayable passage where the listener found speech clear or difficult to understand. | Teacher assesses the audio. Recognition errors alone cannot establish a pronunciation problem. |

**Result for this example** — Feedback only. Two Part 1 answers give limited evidence and there is no audio to evaluate. Ask for a longer turn and follow-up discussion before estimating performance across the test.

**Example with sufficient evidence** — A teacher who hears a fuller sample and enters 6.0, 6.5, 6.0 and 5.5 would see **Speaking practice estimate · 6.0**. Use the existing [classroom calculation](../README.md#how-practice-estimates-work). Missing evidence stays unscored. Never substitute zero or average just the available criteria. Keep practice estimates separate from formal grades.

The [IELTS Speaking test](https://ielts.org/take-a-test/test-types/ielts-academic-test/ielts-academic-format-speaking) spans three parts over 11–14 minutes. [IELTS scoring guidance](https://ielts.org/take-a-test/your-results/ielts-scoring-in-detail) gives the four criteria equal weight. Exercise coverage is a teaching aid. It adds no fifth score.

## Delivery sequence

| Stage | Scope | Release condition |
| --- | --- | --- |
| 23A · Speaking Transcriber and F26 | Teacher upload, exercise editor, private playback, transcript correction, answer boundaries and the existing teacher-scored rubric. Start with one learner per recording. | Test with the tutor using a short exercise, a full mock and a recording containing examiner speech. Verify that correction and approval take less time than the current manual process. |
| 23B · Speaking feedback and F27 | Automatically draft transcripts, notes and four qualitative comments from authorized audio and questions. | Teacher can correct or discard every suggestion. Check missing answers, transcription mistakes, invented evidence and irrelevant feedback before enabling it. |
| [23B.1a · Local comparison](../tools/pronunciation/README.md) | Measure pause timing, pitch, word flags and sound alignment on controlled synthetic clips before Listening. | Compare clean and altered clips, record memory and latency and describe uncertainty. Keep results local. |
| [23B.1b · Public Static Space (merged)](../tools/pronunciation/PILOT.md) | Run Praat WebAssembly locally in the browser with generated tones. Keep private Docker as a separate fallback. | Verify timing against synthetic controls, playback, device costs and absence of audio uploads. |
| [23B.1c · Azure Pronunciation Assessment](azure-pronunciation.md) | Check up to three minutes of learner speech directly. Keep Groq for transcription and feedback. Offer local Praat for pause timing. | Initial integration merged in PR #72. Keep evidence private. |
| [23B.1d · Detailed pronunciation assessment and AI-assisted feedback](azure-pronunciation.md#detailed-assessment) | Review clip scores, timed examples, sound evidence and a Groq practice note. | [Deployed in PR #73](../deploy/render.md#staging-results-for-pr-73). Reuse saved intervals without a three-check cap. |
| [23B.1d.1 · Automatic IELTS feedback refinement](azure-pronunciation.md#automatic-ielts-feedback-refinement) | Update untouched Groq pronunciation and pacing advice after checking a clip. Offer replacements for teacher edits and per-comment undo. | [PR #74 API and frontend deployed](../deploy/render.md#staging-results-for-pr-74). The owner confirmed automatic Groq feedback on staging after PR #75. |
| [23B.1d.2 · Speech runtime reliability](../deploy/render.md#speech-runtime-reliability) | Allow one retry when an offline FFmpeg check times out. | [PR #75 deployed](../deploy/render.md#staging-results-for-pr-75). The owner confirmed Azure pronunciation works. |
| [23B.1d.3 · Teacher review of pronunciation examples](azure-pronunciation.md#review-recognition-errors-before-sharing) | Review every page and exclude or restore misheard words before updating Groq feedback. | [PR #78 deployed](../deploy/render.md#staging-results-for-pr-78). Saved exclusions apply to one occurrence in one clip. |
| [Groq feedback reliability](azure-pronunciation.md#if-groq-feedback-is-missing) | Use every included example and retry only missing comments. | [PR #79 deployed](../deploy/render.md#staging-results-for-pr-79). [PR #80](../deploy/render.md#staging-results-for-pr-80) accepts practice counts and durations and gives Groq specific correction instructions on retry. |
| [23B.1d.4 · Overall feedback](#update-overall-feedback) | Request a short Groq suggestion from the four saved comments in Tools or a course. | [PR #94 deployed and migration 0040 verified](../deploy/render.md#staging-results-for-pr-94). [Live Groq walkthrough pending](../deploy/render.md#verify-overall-feedback). |
| [23B.1d.5a · Simple English](#choose-the-feedback-style) | Choose A2 wording per Groq review. | Check examples and comprehension with new learners. |
| [23B.1d.5b · Change feedback style](#change-a-saved-draft) | Compare a rewrite with saved feedback. | Keep, selectively apply or undo. |
| [23B.1d.6a · Answer updates](#update-feedback-after-correcting-a-transcript) | Suggest a note from a saved correction. | Compare, keep, retry or undo. |
| [23B.1d.6b · Batch updates](#update-feedback-after-correcting-a-transcript) | Select answers and compare one batch. | Verify skipped fields and reminders. |
| [23B.1d.6c · IELTS comments](#update-feedback-after-correcting-a-transcript) | Update text-based criteria, then review the goal. | Verify pacing and pronunciation remain intact. |
| [23B.1d.6d · Transcript history](#update-feedback-after-correcting-a-transcript) | Paste, compare, restore or undo. | Check against the recording. |
| [23B.1d.7a · Folders](#organize-private-reviews) | Create, name and browse private folders. | Check ownership and counts. |
| 23B.1d.7b · Movement | Move one or several reviews by picker or drag. | Undo across folders and Ungrouped. |
| 23B.1d.7c · Folder deletion | Keep reviews by default. | Verify counts, processing and stale confirmations. |
| 23B.1d.7d · Finding and filing | Search, filter, sort and file during upload. | Check the selected folder and mobile controls. |
| [23B.1d.8a–8b · Guided review](azure-pronunciation.md#compare-azure-and-whisper) | Compare Azure and Whisper wording before listening for pronunciation. | Check occurrence choices across filters and pages. |
| [23B.1d.8c · Sound details](azure-pronunciation.md#inspect-sound-details) | Inspect IPA accuracy and possible matches in context. | [Deployed in PR #105](../deploy/render.md#staging-results-for-pr-105). Check tied ranks, missing data and older clips. Keep the sound list private. |
| [23B.1d.9a–9e · Automatic Part 1 review](#automatic-part-1-review) | Save once, then verify transcripts and pronunciation examples. | [PR #107 deployed](../deploy/render.md#staging-results-for-pr-107). [Check long recordings, recovery and corrections](../deploy/render.md#verify-automatic-part-1-review). |
| [23B.1e · Tutor validation](../BRD.md#speaking-transcriber-sequence) | Compare suggestions with tutor judgments. | Evaluate false alarms, missed issues, cost and teacher time. |
| 23C · Private pilot for F33 and F34 | Evaluate automated pronunciation scoring and proposed AI practice bands privately. | Require independent validation before release. F35 automated final grading stays excluded. |

For validation, have two independent qualified raters score consented recordings without seeing model output. Use a held-out set covering different proficiency levels, first languages, accents, devices and noise conditions. Compare model and rater disagreement by criterion and overall, including mean absolute error, agreement within half a band, large errors and cases where the tool withheld an estimate. Set acceptance thresholds before testing. Withhold estimates for poor audio, mixed speakers that cannot be separated or inadequate evidence.

## What the local experiment can tell us

A spoken answer to “What kind of clothes do you usually wear?” has no fixed script. The benchmark supplies a known answer in one test and withholds it in another. A difference from a supplied reference can reflect a different word, a valid pronunciation variant or a transcript error. A pause can reflect thinking time. Neither observation establishes a pronunciation fault.

The synthetic comparison located both extended pauses. OpenPronounce missed the word substitutions and Whisper Phoneme CTC produced negative margins on some clean sounds. The [published pilot](https://nglphucvinh-ielts-pause-lab.static.hf.space/) merged in [PR #59](https://github.com/nglphucvinh/english-teaching-platform/pull/59) measures pauses on generated tones. Physical mobile checks remain open.

For a separate pronunciation check, open **Pronunciation · Private listening checks** and play a learner-only selection. [Azure](azure-pronunciation.md) can suggest words to replay. Select 1–180 seconds and choose **Check with Azure** to send the clip directly. **Check pauses with Praat** analyzes the selected audio in the teacher’s browser. In manual reviews, check the [detailed results](azure-pronunciation.md#detailed-assessment), edit the suggested note and use **Add to Pronunciation** to save it in the existing draft. The teacher controls all scores and release. Classroom audio never goes to the public Space.

Groq [refines eligible comments automatically](azure-pronunciation.md#automatic-ielts-feedback-refinement) unless you choose to review the words first. If Azure heard “awesome” during a hesitation, choose **Exclude** on that row. Choose **Generate Groq feedback** for the first request or **Update Groq feedback** for revised advice. Check **IELTS Speaking feedback** and correct the transcript separately if needed.

## Implementation and remaining safeguards

Steps **23B.1d.5a** and **23B.1d.5b** add [simple English and teacher-controlled rewrites](#choose-the-feedback-style) in both workflows. Complete the [live Groq walkthrough](../deploy/render.md#verify-feedback-style) before tutor evaluation. Ask learners to explain the advice in their own words and try the practice goal. Record misunderstandings and any lost corrections or uncertainty.

- [Processing](../backend/src/speaking_preview.rs) uses direct audio with OpenAI. Groq transcribes first and drafts feedback from text. In Groq mode the teacher must listen to evaluate pronunciation and pace. The initial preview suggests a practice exercise. The separate pronunciation check can then use Azure measurements to draft a more specific note. The prompt asks for uncertainty when evidence is weak, omission of examiner speech and no scores. Check for invented words, incorrect speaker attribution, instructions embedded in the recording and unsupported judgments.
- [Deployment and API details](../README.md#transcriber-api-and-deployment) cover private storage, permission modes, retry limits and manual recovery. Keep other speakers out of the selected clip. Set retention and deletion rules for recordings, drafts and released copies before using real student data.
- The teacher can mark playback times manually. Verify speaker separation and timing independently before automating either. The tutor should compare review time and correctness against manual work.
- The [local Groq check](../PROJECT_STATUS.md#step-23b-provider-switch) used one synthetic clip. The browser walkthrough used a mock provider. Repeat the [two-role checks on staging](../deploy/render.md#verify-speaking-previews-with-two-roles) and review quality, cost and latency with the tutor before classroom use. See the [open checks](../checklist.md#step-23b--speaking-feedback).
