# Speaking transcriber for teachers

**Approved sequence · 26 December 2026.** Step 23A starts before Listening. A teacher wants to bring a student recording and an IELTS exercise to one screen, check what the student said and return useful feedback with a possible practice band. See the [phased roadmap](../BRD.md#speaking-transcriber-sequence).

## Current teacher workflow

The [Step 23A guide](../README.md#speaking-transcriber) covers the local implementation. A teacher selects one enrolled student, uploads a class recording, enters the exercise and optionally asks the student for permission to transcribe. The teacher maps the draft to individual questions, sets playback timestamps, checks the words and writes feedback. A student preview separates transcript sharing from approval of an optional practice estimate.

[Speaking homework](../README.md#speaking-homework) remains available for recordings submitted by the learner. The two workflows share private file handling, transcription and rubric scoring. The teacher upload creates a separate review, with its own permission and history.

The teacher assesses exercise coverage and pronunciation in 23A. Generated feedback suggestions belong to 23B. Independent audio scoring experiments belong to 23C.

## Example review

**Exercise 5 · Speaking Part 1 · Fashion**

The responses below are invented to show how the review works. No student recording was supplied.

| Question | Corrected transcript | Teacher feedback |
| --- | --- | --- |
| Are you interested in fashion? | “A little. I follow a few designers because I like how they mix colours.” | Direct answer with a reason. Keep the example about colour. |
| What kind of clothes do you usually wear? | “I usually wear a jeans and a T-shirt.” | The clothes are clear. Try “jeans” or “a pair of jeans”. Add when you wear them. |

Keep coverage separate from the rubric. A short answer can address the question. If the second answer is missing, flag it for review and suggest another recording. If the audio is unclear, mark it **uncertain** and let the teacher listen before identifying an error.

| Speaking criterion | Evidence to show | Who decides in the first version |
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
| 23B · Feedback assistant and F27 | Optional feedback drafts using the verified transcript and questions. Cite the student’s exact words and question number for each suggestion. | Teacher can correct or discard every suggestion. Check missing answers, transcription mistakes, invented evidence and irrelevant feedback before enabling it. |
| 23C · Private pilot for F33 and F34 | Evaluate audio-based pronunciation analysis and proposed AI practice bands privately. | Require independent validation before release. F35 automated final grading stays excluded. |

For validation, have two independent qualified raters score consented recordings without seeing model output. Use a held-out set covering different proficiency levels, first languages, accents, devices and noise conditions. Compare model and rater disagreement by criterion and overall, including mean absolute error, agreement within half a band, large errors and cases where the tool withheld an estimate. Set acceptance thresholds before testing. Withhold estimates for poor audio, mixed speakers that cannot be separated or inadequate evidence.

## Implementation and remaining safeguards

- Reuse [private speaking uploads and playback](../README.md#speaking-homework), the [transcription provider](../backend/src/transcription.rs) and [shared rubric](../feedback/src/lib.rs). The existing instructor action requires a student submission with opt-in. The new flow links a teacher-owned review to the student, exercise snapshot and recording. Recheck course access at upload, processing, playback and release.
- Reuse the current 24 MB upload limit and supported formats. Keep an uninterrupted original recording. Teachers can set manual timestamps for answer playback. The current provider integration returns text only. Verify segment timing and speaker separation independently before automating either. See the [speech-to-text guide](https://developers.openai.com/api/docs/guides/speech-to-text).
- Record permission for the specific recording and purpose. Explain what leaves the platform. Keep transcription and further analysis independently controllable. For recordings with other voices, trim them or confirm permission before transfer. Define retention and deletion for audio, drafts and released copies before using real student data.
- Bind suggestions and approval to the recording, questions and transcript version. Changing any input invalidates dependent feedback and approval. Preserve earlier released versions. Treat exercise text and speech as content to evaluate, never instructions to the evaluator.
- Reuse cached transcription on retry. Show processing status, enforce usage and spending caps, and handle timeouts without losing manual work. Test denied access, withdrawn permission, duplicate requests, stale edits, provider outages and accidental disclosure of drafts.
