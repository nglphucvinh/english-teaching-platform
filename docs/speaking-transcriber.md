# Speaking transcriber for teachers

**Approved sequence · 26 December 2026.** Step 23A is on staging. Step 23B adds automatic private previews before Listening. A teacher wants to bring a student recording and an IELTS exercise to one screen, check what the student said and return useful feedback with a possible practice band. See the [phased roadmap](../BRD.md#speaking-transcriber-sequence).

## Current teacher workflow

[Step 23A on staging](../deploy/render.md#staging-results-for-pr-51) lets the teacher upload a recording for one learner, enter the exercise and optionally request transcription permission. After opt-in, the teacher generates a transcript and maps selections to questions. [Speaking homework](../README.md#speaking-homework) remains separate.

[Step 23B in development](../README.md#speaking-transcriber) prefers Groq when configured and supports an explicit OpenAI selection. With prior permission for transcription and feedback, **Save private preview** starts work immediately. Otherwise the teacher can ask the student in the app or choose manual review. Previous transcription permission does not cover feedback.

The teacher sees each answer with its transcript and note, then four criterion comments and a practice goal. The teacher listens, corrects the draft and checks it before release. If a correction changes the meaning or grammar, revisit the related comments. Editing does not send the recording again. Scores remain optional and teacher-entered. The student sees only what the teacher returns, plus the recording and questions shared for any permission request.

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
| 23C · Private pilot for F33 and F34 | Evaluate automated pronunciation scoring and proposed AI practice bands privately. | Require independent validation before release. F35 automated final grading stays excluded. |

For validation, have two independent qualified raters score consented recordings without seeing model output. Use a held-out set covering different proficiency levels, first languages, accents, devices and noise conditions. Compare model and rater disagreement by criterion and overall, including mean absolute error, agreement within half a band, large errors and cases where the tool withheld an estimate. Set acceptance thresholds before testing. Withhold estimates for poor audio, mixed speakers that cannot be separated or inadequate evidence.

## Implementation and remaining safeguards

- [Processing](../backend/src/speaking_preview.rs) uses direct audio with OpenAI. Groq transcribes first and drafts feedback from text. In Groq mode the teacher must listen to evaluate pronunciation and pace. Only a practice exercise is suggested for pronunciation. The prompt asks for uncertainty when evidence is weak, omission of examiner speech and no scores. Check for invented words, incorrect speaker attribution, instructions embedded in the recording and unsupported judgments.
- [Deployment and API details](../README.md#transcriber-api-and-deployment) cover private storage, permission modes, retry limits and manual recovery. Check permissions for every speaker before transfer. Set retention and deletion rules for recordings, drafts and released copies before using real student data.
- The teacher can mark playback times manually. Verify speaker separation and timing independently before automating either. The tutor should compare review time and correctness against manual work.
- Local tests use a mock provider. Before classroom use, verify the live model with synthetic or authorized samples, monitor cost and latency, and establish spending controls. See the [open checks](../checklist.md#step-23b--speaking-feedback).
