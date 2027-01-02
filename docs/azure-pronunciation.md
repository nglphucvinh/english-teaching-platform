# Azure Pronunciation Assessment for the Speaking Transcriber

**[Automatic Part 1 review](../deploy/render.md#staging-results-for-pr-107) and [private sound details](../deploy/render.md#staging-results-for-pr-105) are live on Render staging · 2 January 2027.** Teachers can [review every replay candidate](#review-recognition-errors-before-sharing) before or after Groq drafts coaching. Azure provides the pronunciation assessment. Praat provides local pause timing. The [integrated F0 test](#integrated-f0-test) covers the earlier local worker. Live three-minute measurements remain open.

## Teacher workflow

For **new Tools Part 1 Groq previews**, follow [Automatic Part 1 review](speaking-transcriber.md#automatic-part-1-review). Saving starts the check when a clip is selected. Over three minutes, choose the learner section before or after saving. The following steps cover the separate check in other workflows.

1. For a [private assessment](speaking-transcriber.md#private-assessments-in-tools), open **Tools → Speaking Assessment** and choose a part or reopen a review. For a [course review](speaking-transcriber.md#current-teacher-workflow), open the transcriber and choose an existing draft or **New speaking review**. For a new AI draft, choose **Save private preview**. Groq transcribes and drafts feedback. OpenAI stays selectable. In these workflows, you start Azure separately.
2. Choose **Load recording** and expand **Pronunciation · Private listening checks**. Listen first to exclude other speakers. For a learner-only recording of 1–180 seconds, choose **Use whole recording**. This sets both times without seeking or sending audio. For longer recordings or individual answers, enter the start and end in seconds or choose **Use current time** under each field. **Play selection** previews the clip.
3. To delay Groq coaching, tick **Review words before sending examples to Groq**. Choose **Check with Azure**. The platform agreement covers processing. This action sends only the selected audio, with no student request or confirmation dialog. Tools reviews stay private to the teacher. In a new course review, the learner receives the recording and questions only when the teacher returns feedback. Choose the play button beside a word to replay it in context. Expand the word to inspect the evidence. Listen before writing any comment.
4. Wait for **You can leave now** before navigating away or closing the tab. The server finishes the assessment even with the browser closed. If you stay, the timer and compact **Checking pronunciation** indicator track progress.
5. Check the original review in Tools or the course speaking list. Reopening while the check is running resumes the timer. When the assessment is ready, expand **Pronunciation** and choose **View saved assessment**. You only need to load the recording again for playback or a new clip. Returned suggestions leave your draft intact.
6. If a check fails, read the red alert below the check buttons. A collapsed panel shows **Error** until you reopen it to read the details. Your selection stays in place. You can change the clip, retry the check or choose **Check pauses with Praat** when available.

The leave warning applies while the server is confirming the request. If you leave before confirmation, reopen the review and check its status and **Saved clips** before trying again. An accepted request may already count toward Azure usage. Normal draft saving and unsaved edit warnings still apply. Returning course feedback or deleting the review clears private results and ends access to any pending check.

Praat is also available when Azure is disabled or its quota is exhausted. It runs in a browser worker using the same [pause detector](../tools/pronunciation/static/src/analysis.js) as Pause Lab. It loads about 25 MB on first use, decodes recordings up to 20 minutes locally and marks internal quiet intervals of at least 0.25 seconds. Unsupported codecs, silence or worker failures leave playback and editing available. No classroom recording goes to Hugging Face or Docker.

For “What kind of clothes do you usually wear?”, the question belongs in the existing exercise and feedback workflow. Send Azure only the selected learner audio. A spontaneous answer has many valid wordings. Use **unscripted** assessment with an empty reference. Never use the exercise questions, a model answer or an unverified Whisper transcript as a script. Reserve scripted mode for a separate read-aloud exercise with an exact passage.

For example, a candidate marker could say “Replay 00:12–00:14 and check whether ‘comfortable’ was clear.” The teacher should verify the word against the audio. Recognition mistakes, accent variation and pauses for thought can all be misleading. Suppress uncertain or missing findings. **Never convert Azure scores to IELTS bands**, average them into the four criteria or release raw diagnostics. Scoring experiments remain in Step 23C.

## Assessment notifications

Once the server accepts your check, you can keep teaching on another page. An in-app notification appears when the check finishes. Choose **View results** to open the saved interval directly. **Review and retry** opens the failure details and leaves the decision to retry with you. If several checks finish together, **View notifications** opens the Inbox. The same review and its history already show status inline.

- Close a notification with **×** to leave it unread. View the result or failure details, or choose **Mark read** in the Inbox, to clear the unread badge for that item.
- If the tab was closed, check **Inbox → Notifications** on your return. The latest check per review appears for up to 30 days. Starting another check on the same review replaces its notification. Earlier saved intervals remain under **Saved clips**.
- Under **Inbox → Settings**, turn off **Pronunciation assessments** to hide this category and its unread count. Review history remains available.
- Only the review owner sees notifications. They include the review title and status. Scores, audio and coaching stay in the review. Returning feedback, deleting the review or losing access removes the notification.

[Migration 0038](../backend/migrations/0038_pronunciation_notifications.sql) uses the current job and Inbox read receipts. A recent unread completion can trigger one popup across tabs within ten minutes. Older items stay in the Inbox. Teacher Tools items use a null course ID. The API checks the current course, teacher, learner and enrollment before including course items. Existing completed assessments from before deployment stay in review history without generating alerts.

## Detailed assessment

The [worker](../backend/src/azure_speech.py) summarizes final utterances from [Azure Pronunciation Assessment](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/how-to-pronunciation-assessment). All scores use a 100-point scale. The application computes the clip averages.

| Field | Interpretation |
| --- | --- |
| Word accuracy | Mean accuracy across all scored word occurrences, including repetitions |
| Fluency | Mean of utterance fluency weighted by scored word count. Unavailable if any scored utterance lacks fluency. |
| Words assessed | Number of word occurrences with an Azure accuracy score |
| Worth replaying | Count of occurrences explicitly flagged `Mispronunciation` or scoring below 75. An occurrence meeting both conditions counts once. |

The **75** threshold is a provisional practice prompt for tutor validation. New checks keep every replay candidate in playback order, with [sound details](#inspect-sound-details) when available. Use **Next** and **Previous** to review 12 at a time. For 26 candidates the pages show 1–12, 13–24 and 25–26. The included and excluded counts cover all pages. Listen for recognition errors before writing feedback. A result with zero candidates still shows the summary. A missing score for every word is an assessment failure.

### Compare Azure and Whisper

**Steps 23B.1d.8a and 8b · [Deployed in PR #103](../deploy/render.md#staging-results-for-pr-103).** In Tools and course reviews, new Groq previews request [Whisper word timestamps](https://console.groq.com/docs/speech-to-text) during the original upload. Azure still assesses spontaneous speech without a script. Comparing the results uses no provider requests.

1. When the two recognizers give different words for a clearly matched time, the list opens on **Wording differs**. The first example is expanded. Read **Azure heard** and **Whisper heard**, then replay the phrase. Either recognizer can be wrong. If you reopened a saved clip, choose **Load recording** for playback.
2. Choose **All** to see every saved candidate in time order. Open a word to see why it appears, its accuracy and available sound evidence. A missing comparison can mean agreement, uncertain timing or unavailable evidence. Listen before drawing conclusions about intelligibility.
3. **Exclude** or **Restore** changes just that occurrence. The totals cover both views and every page. Switching views does not exclude anything. For example, if 3 of 26 differ and you exclude one, 25 stay included. Only an explicit coaching update changes previously generated suggestions.

The comparison uses the original Whisper wording. [Teacher transcript edits](speaking-transcriber.md#update-feedback-after-correcting-a-transcript) stay independent. Manual, OpenAI and older text-only reviews retain the full replay list. If no differences qualify, the filter stays hidden. Rechecking Azure cannot recover missing Whisper timings.

**Timing and privacy.** [Migration 0043](../backend/migrations/0043_whisper_words.sql) adds optional private timing data. The [matcher](../backend/src/whisper.rs) compares recording-relative intervals, including for clips starting partway through a recording. It requires at least 80 ms of overlap covering at least 70% of each word. It skips competing overlaps and ambiguous tokens. It ignores case and surrounding punctuation and treats straight and curly apostrophes alike. Internal apostrophes and hyphens still distinguish words such as “we’re” and “were” or “re-sign” and “resign”. These provisional thresholds need tutor validation. Invalid timing data leaves transcription usable.

Only the owning teacher sees matched alternatives in a pronunciation result. The underlying timing track stays out of stored Azure evidence, coaching payloads, notifications and released feedback. Release, permission withdrawal or review deletion clears the track. No automatic exclusions, transcript changes or IELTS band adjustments occur.

### Inspect sound details

**Step 23B.1d.8c · [Deployed in PR #105](../deploy/render.md#staging-results-for-pr-105).** In Tools or a course review, replay the phrase and check the wording first. Expand a word and open **Sound details**. Each button shows a sound in the International Phonetic Alphabet (IPA) and Azure’s accuracy score out of 100. Choose a sound with a tap, Enter or Space. The play button replays the surrounding phrase.

- A single lowest score opens selected. When several sounds share the lowest score, listen to the whole word first. When **Wording differs** appears, the sound sequence follows Azure’s word and starts without a selection.
- The expected sound comes from Azure’s recognition of spontaneous speech. Azure can rank that sound first even when its accuracy is low. A different leading match suggests a possible difference. Tied matches have equal rank. If estimates are unavailable, the score can still be useful.
- Listen for intelligibility in context and recurring patterns. A match alone cannot establish a substitution, omission or insertion. The teacher decides what to share and sets every IELTS band.

Opening the panel or selecting a sound changes no exclusions, feedback, transcript or scores. Older checks retain their original lowest sound when available. Opening them never resends audio to fill in missing details.

**Data boundary.** The [worker](../backend/src/azure_speech.py) requests [IPA and five candidate sounds](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/how-to-pronunciation-assessment#assess-spoken-phonemes) during the same continuous assessment. Only replay words can carry the optional `sounds` list in the teacher response. [Migration 0044](../backend/migrations/0044_pronunciation_sound_details.sql) stores the lists separately in `pronunciation_results.sound_details` on the same private row. The original `evidence` JSON stays readable by older API replicas. When details are available, each cue has a matching position, including an empty list for any word without details. Older rows keep a null column. Each entry holds the expected symbol, accuracy and distinct highest-ranked symbols. Candidate scores, lower ranks and sound timings are discarded. Each word allows up to 24 sounds, each symbol up to 16 UTF-8 bytes. Incomplete or overlong sequences fall back to the original single sound where possible. If the worker response exceeds 1 MiB, it drops the detailed lists before retrying serialization.

Groq still gets at most the single lowest sound per included word. New checks use IPA for that symbol. The new list and alternative matches stay out of coaching, notifications and released feedback. Release or deletion clears the private assessment. No backfill, new setting or additional provider is needed.

### Review recognition errors before sharing

1. For a new clip, tick **Review words before sending examples to Groq** to wait for teacher review. Leave it unchecked for automatic coaching.
2. Replay each uncertain word. If the student hesitated and said “some” where Azure heard “awesome”, choose **Exclude** on that occurrence. The row stays in place with a **Restore** action. Another occurrence of the same word stays eligible.
3. Choose **Generate Groq feedback** or **Update Groq feedback** to save all pages together. Without Groq, choose **Save word choices**. Save or discard changes before switching clips or previewing feedback.
4. Check the comments and correct the transcript separately if needed. If generation fails, the saved exclusions remain. Review any earlier draft wording before sharing.

The summary cards keep Azure’s original measurements. Groq receives the remaining scored word count, recalculated word accuracy when available and the clip’s original fluency measurement. When older clips lack an exact score total, an exclusion leaves accuracy unavailable for coaching. New feedback requests include every remaining replay candidate across all pages, including repetitions. With 26 candidates and two exclusions, Groq receives 24 examples. The prompt asks it to look for recurring patterns supported by multiple examples and highlight two or three distinct words when available. These are listening prompts for the teacher to verify.

Older results may have saved just 12 candidates. **Recheck with Azure for all words** sends the same interval to Azure again and consumes the displayed quota. A successful recheck replaces the old evidence and exclusions and waits for manual Groq generation. Azure may recognize different words on a new pass.

Groq coaching and retries follow the review’s [feedback style](speaking-transcriber.md#choose-the-feedback-style). Applying or undoing a rewrite clears cached Groq wording for saved clips. Azure measurements and exclusions stay available. Reopen the saved assessment and choose **Generate Groq feedback** for fresh coaching without another Azure call. After a rewrite, check suggested replacements before using them.

For Groq reviews with the same provider configured, **Check with Azure** asks Groq for coaching by default. Step 23B.1d.1 returns separate pronunciation and pacing suggestions in that request. The follow-up sends summary measurements and included words with scores, flags and the single lowest sound when available. It excludes the recording, full transcript, exercise, timestamps and account details. Older transcription-only requests do not enable Groq coaching. OpenAI reviews still show the Azure assessment. No provider switch occurs.

In manual reviews, edit the practice note, then choose **Add to Pronunciation** to append the text to the existing teacher comment. Drafts save automatically. Only course reviews can be returned to a student. **Dismiss note** affects the current view. Reopening a saved assessment restores the original evidence, saved exclusions and latest suggestion. Unapplied edits in the practice note are temporary.

Select **Saved clips** and **View saved assessment** to reopen an exact interval without resending audio. **Generate Groq feedback** requests missing feedback without resending audio. There is no per-recording check limit. Each new interval consumes the shared monthly allowance. Results from the earlier replay-only version cannot be restored.

### If Groq feedback is missing

Word choices are saved before coaching starts. The API can retry a temporary failure once. If one comment passes the checks and the other fails, the valid one stays saved. Choose **Retry pronunciation feedback** or **Retry fluency feedback** to fill the gap. If both are missing, choose **Retry Groq feedback**. An earlier comment may still appear in the draft, so check both fields against the recording before sharing.

A retry uses the saved assessment and can consume another Groq request. It uses no Azure quota. Changing word choices starts a fresh pair of suggestions. Reopening a saved clip alone never regenerates cached comments. If the problem persists, give the administrator the reference shown beside the error. See [Render diagnostics](../deploy/render.md#diagnose-groq-pronunciation-feedback).

**[Feedback validation is live on staging](../deploy/render.md#staging-results-for-pr-80).** The app accepts exercise instructions such as “Repeat this sentence 3 times” or “Practise for 30 seconds” and combines extra spaces, tabs and line breaks into one space. It still rejects band references, scores such as `85/100` and numbers outside supported practice quantities. Teachers assign the scores.

When a comment fails validation, the next request tells Groq which field to correct and how. If the other comment passed, Groq is asked to leave it empty and the saved comment is kept. This works on the automatic retry and when a teacher retries after reopening the clip. The request never quotes the rejected text.

In [API logs](../deploy/render.md#backend-log-levels), an automatic retry starts with `WARN`. Recovery produces `INFO`. A second validation failure or rejected credentials produce `ERROR`. Rate limits, exhausted Azure quota and busy slots stay at `WARN`. A manual retry starts a new reference. The browser still shows a warning with the reference on a final coaching failure.

## Automatic IELTS feedback refinement

**Automatic refinement requires a successful Azure check.** Leave the review-first option unchecked for the [automatic workflow introduced in PR #74](../deploy/render.md#staging-results-for-pr-74). Open a private Groq preview, load the recording, select the learner’s answer and choose **Check with Azure**. Keep the editor open for automatic updates to untouched comments. If you leave and return, you can review each saved suggestion before applying it. Review the status message and scroll to **IELTS Speaking feedback**.

| Criterion | What changes in an untouched Groq draft |
| --- | --- |
| Pronunciation | The new exercise uses the selected clip’s word and sound evidence and replaces the initial transcript-only practice disclaimer. |
| Fluency and coherence | The original advice about connecting ideas remains. The latest pacing exercise replaces the previous one. Without a fluency score the comment stays unchanged. |
| Lexical resource and grammatical range and accuracy | Both comments stay unchanged. |

A fresh automatic check or successful Groq generation can update the draft. Each criterion is checked independently when the result arrives. If you typed a comment, the app keeps it and shows a suggested replacement. Choose **Replace** for that criterion or **Keep my comment**. Older edited drafts without reliable history also use this choice.

Choose **Undo** under an automatically updated comment to restore its previous wording, even after the draft has saved and reopened. Typing a change, accepting a replacement or undoing an update protects that criterion from later automatic changes. Reopening a saved assessment offers suggestions without changing the draft. An older saved clip can have pronunciation advice alone.

Wait for **Last saved**. Check the transcript and feedback against the recording again before returning the report. Automatic updates leave answers, overall feedback and teacher-entered marks unchanged. To reflect the revised comments in a new practice goal, choose [**Suggest update** beside Overall feedback](speaking-transcriber.md#update-overall-feedback). Students see the reviewed comments only. Private suggestions and undo history are cleared at release.

## Local test result

On 29 December 2026, Speech SDK 1.53.2 assessed the pinned 3.327-second synthetic Samantha clean answer in unscripted English (en-US), with phoneme detail enabled and prosody disabled. Azure returned accuracy 98/100, fluency 99/100, nine words with scores and timings, and 37 phonemes. This confirms one short request worked. It establishes neither classroom accuracy nor an IELTS band. No learner recording was used. The local prompt kept the key in memory only. Verify quota consumption separately in Azure.

## Live sound validation

On 2 January 2027, three synthetic Samantha clips (3.327, 3.316 and 34.713 seconds) ran directly through Speech SDK 1.53.2 in Southeast Asia. Continuous unscripted `en-US` used an empty reference, IPA, five candidates and no prosody. All 326 phonemes across 105 scored words had accuracy, timings and five ranked matches, including 33 phonemes starting after 30 seconds. All 18 phonemes in the four replay words had estimates.

In “warm”, /w/ scored 44 while /w/ still ranked first. In “prefer”, /i/ and /ɪ/ tied. All sounds in “clothes” scored 59. The deliberate change from “jeans” to “beans” produced two different recognized words, both scored 100. These observations support checking wording and listening in context. They establish data availability only. Classroom usefulness and IELTS agreement remain untested.

The direct probe used 41.356 seconds of audio outside the app budget. Azure metering for this run was not verified. No learner audio, Groq or staging database was involved.

## Integrated F0 test

On 29 December 2026 at 00:25 UTC, a temporary local SQLx test ran two synthetic Samantha recordings through the Axum upload, review, permission and assessment routes. The Azure portal showed **Free** in Southeast Asia. The test used a disposable database, in-memory storage, FFmpeg and the embedded worker with the real Speech SDK. Prosody stayed off. A one-time local prompt supplied the key. No student audio, Groq requests or staging resources were involved.

| Selected audio | HTTP | Response time | Utterances | Words scored | Replay cues | Local reservation |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Short answer, 3.327 s | 200 | 3.38 s | 1 | 9 | 0 | 4 s |
| Longer answer, 34.713 s | 200 | 15.44 s | 7 | 87 | 2 | 35 s |

The test removed 500 ms of padding at each end. An offline pass matched the decoded PCM to both selected intervals byte for byte. For the live run, a temporary observer counted final events and checked timing without retaining provider payloads. After a five-second pause, the last sentence began around 31.7 s. Azure recognized “winter” and the last scored word ended at 34.55 s. Both stale resubmissions returned 409. The student review response exposed neither replay cues nor the teacher’s attempt count.

**Azure Monitor** showed **4 s before and 43 s after** in the same resource’s [Audio Seconds Transcribed](https://learn.microsoft.com/en-us/azure/azure-monitor/reference/supported-metrics/microsoft-cognitiveservices-accounts-metrics) sum over the last 24 hours. The updated reading appeared at one-minute granularity. The **39 s increase** matched the application reservation for 38.040 s of audio rounded up per request. This measures usage for the test window. It does not establish a monthly balance, invoice amount or classroom accuracy.

## First Azure test

1. In the [Azure portal](https://portal.azure.com/), check the active subscription and create or select a [Speech-capable resource](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/get-started-speech-to-text?pivots=programming-language-python) in a dedicated resource group. Select a [supported region](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/regions) suitable for the classroom's processing requirements. Southeast Asia (`southeastasia`) is one candidate. Choose **Free (F0)** if offered. Verify the resource tier before testing. A pay-as-you-go subscription alone does not tell you which tier the resource uses.
2. Use [Microsoft Foundry's pronunciation assessment tool](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/pronunciation-assessment-tool) in **Speaking** mode with `en-US`. Confirm the tool is connected to the F0 resource and prosody is off. If you cannot verify those settings, use the local setup below with the F0 key. Start with a short synthetic spoken answer. Compare a clean and a longer-pause version from [the benchmark](../tools/pronunciation/README.md). The square waves in Pause Lab are unsuitable for pronunciation assessment. Check word recognition, timing, no-speech behavior and cost before trying a longer synthetic answer.
3. Obtain the resource key and matching region from the resource's **Keys and Endpoint** page. Store them as `SPEECH_KEY` and `SPEECH_REGION` in a private local environment or the processing service's secret settings. Use an endpoint when required by the selected resource. Never use a subscription ID as a key. Never put credentials into Leptos, the Space, Git, request logs or chat.
4. Before student use, agree on data flow, regional processing, deletion and spending limits with the owner and tutor. [Microsoft's Speech privacy guidance](https://learn.microsoft.com/en-us/legal/cognitive-services/speech-service/speech-to-text/data-privacy-security) describes pronunciation assessment retention. The platform still controls its own copies, logs, drafts and backups. Keep audio logging off and test with synthetic material first.

### Free pilot and limits

[Azure Speech pricing](https://azure.microsoft.com/en-us/pricing/details/cognitive-services/speech-services/) lists five shared real-time speech-to-text audio hours per month on F0. [Microsoft’s assessment table](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/pronunciation-assessment-tool#pricing) includes unscripted accuracy and fluency in baseline pricing. [Microsoft Q&A guidance](https://learn.microsoft.com/en-us/answers/questions/6091551/azure-speech-f0-russian-ru-ru-pronunciation-assess) indicates baseline assessment should use that same allowance. Verify a short synthetic call and check resource metrics before relying on it. The pricing table gives no separate pronunciation allowance.

For this trial, leave prosody disabled. Limit usage to [one real-time recognition request at a time](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/speech-services-quotas-and-limits) across the resource. The application reserves up to 250 minutes by default, leaving 50 minutes of headroom if the full F0 allowance is available. The table below illustrates aggregate durations across multiple clips. Stop on quota exhaustion and offer manual review. Never switch to a paid resource automatically.

### Paid comparison only

Azure bills [baseline assessment](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/how-to-pronunciation-assessment) at standard speech-to-text rates. [Prosody is an enhanced add-on](https://azure.microsoft.com/en-us/pricing/details/cognitive-services/speech-services/). The [Azure retail API for Southeast Asia S1](https://prices.azure.com/api/retail/prices?$filter=armRegionName%20eq%20%27southeastasia%27%20and%20productName%20eq%20%27Azure%20Speech%27%20and%20skuName%20eq%20%27S1%27%20and%20priceType%20eq%20%27Consumption%27) listed USD 1.00 per audio hour for `S1 Speech To Text` and USD 0.30 per audio hour for `S1 Speech to Text Enhanced Feature Audio` on 29 December 2026. S1 is the retail meter label. The [Speech resource tiers](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/speech-services-quotas-and-limits) are Free (F0) and Standard (S0). These paid examples assume one pass, standard real-time processing and no other add-ons.

| Audio submitted | Baseline | With prosody |
| --- | ---: | ---: |
| One 3-minute answer | $0.050 | $0.065 |
| One 12-minute recording | $0.20 | $0.26 |
| 100 three-minute answers | $5.00 | $6.50 |

Confirm subscription prices, currency, tax and other service costs separately. A pay-as-you-go subscription does not establish the Speech resource tier. [Azure budgets](https://learn.microsoft.com/en-us/azure/cost-management-billing/costs/tutorial-acm-create-budgets) alert without stopping usage. Enforce a separate application limit in audio seconds, reserve usage atomically before dispatch, bound concurrency and require explicit retry after a timeout that might already have incurred charges. No chargeable action should run on autosave or reload.

## Local setup

Use the [development database and API](../README.md) with synthetic recordings only. Install Node.js 20+ and npm for Trunk. The API applies [migration 0031](../backend/migrations/0031_pronunciation_direct.sql), [migration 0032](../backend/migrations/0032_pronunciation_results.sql), [migration 0033](../backend/migrations/0033_pronunciation_fluency.sql), [migration 0034](../backend/migrations/0034_pronunciation_review.sql) and [migration 0035](../backend/migrations/0035_pronunciation_feedback_rejections.sql) even when Azure is off. They retire the old per-clip permission state and check limit while retaining usage. No migration dispatches audio.

Install Python 3.12 and FFmpeg. From the repository root, create the SDK environment once. The local benchmark directory is ignored by Git.

```sh
python3.12 -m venv tools/pronunciation/.local/azure-env
tools/pronunciation/.local/azure-env/bin/python -m pip install azure-cognitiveservices-speech==1.53.2
```

Run the API from a zsh subshell with a hidden prompt. Use the region identifier from the Speech resource. Keep the existing Groq configuration on the backend. Use an absolute FFmpeg executable path if it is outside PATH. On the development Mac, `imageio-ffmpeg==0.6.0` is available in the ignored SDK environment. The example uses it if the system has no FFmpeg.

```sh
cargo build --locked -p english-platform-backend
(
  export SPEECH_PYTHON="$PWD/tools/pronunciation/.local/azure-env/bin/python"
  export SPEECH_FFMPEG="$(command -v ffmpeg || "$SPEECH_PYTHON" -I -c 'import imageio_ffmpeg; print(imageio_ffmpeg.get_ffmpeg_exe())')"
  [[ -x "$SPEECH_FFMPEG" ]] || { echo "FFmpeg is unavailable"; exit 1; }
  read -r "SPEECH_REGION?Speech region (e.g. southeastasia) "
  read -rs "SPEECH_KEY?Speech resource key "
  echo
  export SPEECH_KEY SPEECH_REGION
  export SPEECH_MONTHLY_SECONDS=15000
  APP_ENV=development ./target/debug/english-platform-backend
)
```

In a separate terminal run `cd frontend && trunk serve`. Stop the API to end the temporary session. Leave `AZURE_PRONUNCIATION_ENABLED` unset for automatic selection. To disable Azure explicitly, set it to `false` and restart. An explicit `true` is still supported. Invalid override values disable Azure. A missing key, invalid region format, missing executable path or out-of-range budget disables the provider. Failures after dispatch still consume reserved seconds. Keep both paths and all credentials on the server. Use the separate [Render build and startup checks](../deploy/render.md#optional-step-23b1c-pronunciation-checks).

## API and privacy

For [automatic Part 1 reviews](speaking-transcriber.md#automatic-part-1-review), the server runs Azure inside the private preview. Reopen evidence with `cached_only: true`. A cache miss cannot dispatch audio. Save word choices with the draft and send the saved version and generation to [`POST /api/tools/transcriber/{id}/regenerate`](../README.md#transcriber-api-and-deployment). Only an explicit clip on that endpoint can start another Azure check. The preview supplies the progress and Inbox result for the whole run.

For separate checks in [Teacher Tools](speaking-transcriber.md#private-assessments-in-tools), use `/api/tools/transcriber/{id}/pronunciation` with the same request and response as the course endpoint below. Read `pronunciation.attempts` from the teacher review. Send the selected times in milliseconds and the current attempt count.

| Action | Method and path | JSON body | Success |
| --- | --- | --- | --- |
| Start a check | `POST /api/courses/{course}/transcriber/{id}/pronunciation` | `{"start_ms":1200,"end_ms":181200,"attempts":0,"background":true}` | HTTP 202 with `{"job":42}` for new work. Cached assessments return HTTP 200 immediately. |
| Read progress or results | `GET /api/courses/{course}/transcriber/{id}/pronunciation?job=42` | None | HTTP 200 with `state` (`working`, `ready` or `failed`), optional `error_status` and the saved `result` when ready. |

The teacher list includes `pronunciation_state`. The detail response includes the latest `pronunciation.job` with its ID, interval, elapsed seconds, state and error status. Reading progress never starts another check. Requests without `background` retain the synchronous HTTP 200 response with `cached`, `evidence`, `revision`, `excluded` and optional coaching. After HTTP 202, failures such as 422 and 429 appear in `error_status`.

[Migration 0043](../backend/migrations/0043_whisper_words.sql) stores up to 10,000 original words with start and end times in milliseconds. Fresh, cached and completed background responses can include `whisper_word` on an individual cue when [comparison](#compare-azure-and-whisper) finds a difference. The API computes it on read. Exclusion requests always refer to the unfiltered cue index.

[Migration 0042](../backend/migrations/0042_private_speaking_folders.sql) protects [private folders](speaking-transcriber.md#organize-private-reviews) during synchronous audio checks in Tools. The API marks the review busy before reading the recording and clears the marker on success or error. If the process is interrupted, the marker expires after seven minutes. This prevents permanent folder deletion during processing without creating a background notification.

[Migration 0037](../backend/migrations/0037_pronunciation_jobs.sql) keeps the latest job per review. Each accepted check runs in the API process with a 405-second deadline. If the process stops, the job expires after seven minutes from acceptance. Saved Azure evidence remains available even if coaching was interrupted. Otherwise the teacher can retry explicitly. No worker automatically resends audio after a restart.

- [Axum](../backend/src/pronunciation.rs) checks the clip length, active teacher, ownership, attempt count and unreleased review. Course reviews also require an active student and enrollment. It rechecks access before dispatch and before returning cues. Release clears the interval and invalidates late responses.
- FFmpeg reads a temporary file and extracts [16 kHz mono signed 16-bit PCM](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/how-to-use-audio-input-streams) from WAV, MP3, M4A or WebM. If the decoded audio falls short of the selected interval by up to 50 ms, the API appends silence to preserve the requested duration. Only that PCM goes to the [Python worker](../backend/src/azure_speech.py). It uses [continuous recognition](https://learn.microsoft.com/en-us/python/api/azure-cognitiveservices-speech/azure.cognitiveservices.speech.speechrecognizer?view=azure-python) for unscripted `en-US` with phoneme detail and prosody disabled.
- Invalid ranges, decoder failures, larger duration mismatches and digital silence return HTTP 422 before any Azure quota reservation. Look for `pronunciation clip rejected` at WARN level with `invalid_range`, `decoder_failed`, `duration_mismatch` or `silent_clip`. These warnings omit recording details and raw decoder output.
- The teacher review lists saved millisecond pairs in `pronunciation.saved`. `attempts` is a concurrency token. Set `retry_feedback: true` for a feedback-only retry on a cached interval. A cache miss on that path returns 409 without contacting Azure.
- Coaching errors can accompany an HTTP 200 saved assessment. The optional `feedback_issue` contains a fixed `code`, a random `reference` and the number of Groq `attempts`. Zero attempts means dispatch was blocked. Check both suggestion fields independently. A missing Azure fluency measurement requires no fluency suggestion.
- [Migration 0035](../backend/migrations/0035_pronunciation_feedback_rejections.sql) stores only fixed [validation reasons](../deploy/render.md#validation-reasons-after-migration-0035) for rejected comments. A validation failure can include `feedback_issue.reasons` such as `{"fluency":"numeric_content"}`. The private cache clears each reason on success and resets both on a selection change or a fresh assessment. Release deletes the row.
- [Migration 0034](../backend/migrations/0034_pronunciation_review.sql) adds private exclusions and a revision for each interval. Set `defer_feedback: true` for review before coaching. Submit `"selection":{"revision":0,"excluded":[0,25]}` with the returned revision and sorted, unique, zero-based cue indices. An empty list restores all words. Changes invalidate old suggestions. A cache miss or stale revision returns 409. Only an explicit `refresh_revision` matching an older truncated result can resend a saved interval to Azure.
- [Migration 0032](../backend/migrations/0032_pronunciation_results.sql) stores bounded evidence and optional Groq text by immutable file ID and exact interval. [Migration 0033](../backend/migrations/0033_pronunciation_fluency.sql) adds a nullable pacing suggestion. Earlier results remain readable. The API checks ownership before reading or saving and checks enrollment for course reviews. Deleting a review or returning course feedback removes all private pronunciation results for that recording. Raw provider responses, extra audio copies and full Azure transcripts are never saved. The student report includes only criteria in the teacher-reviewed draft. It excludes private history and unused suggestions.
- The database reserves rounded-up seconds before sending, including failed or timed-out attempts. `SPEECH_MONTHLY_SECONDS` accepts 1–18,000, defaults to 15,000 and resets by UTC calendar month. It cannot track other apps using the resource. Use the same configuration on all replicas. One in-flight check uses a 270-second lease with a 240-second worker deadline. Reopening saved intervals and updating feedback bypass the budget reservation. Busy or exhausted requests return 429. Stale reviews or attempts return 409. Retry explicitly after checking the current state.

## Verification

With local PostgreSQL configured as in the [README](../README.md), run the offline tests from the repository root. The Debian 12 check requires Docker and downloads system packages and the pinned SDK. It uses no Azure credentials. The browser check requires Chrome and a development build pointing at localhost. It uses generated tones, a temporary database and simulated Azure and Groq providers.

```sh
python3 -B -m unittest discover -s backend -p test_azure_speech.py
bash deploy/test-render-speech.sh
cargo test --locked -p english-platform-backend pronunciation
(cd tools/pronunciation/static && npm ci --ignore-scripts)
(cd frontend && trunk build)
cargo test --locked -p english-platform-backend pronunciation_browser -- --ignored --nocapture --test-threads=1
cargo test --locked -p english-platform-backend teacher_tools_browser -- --ignored --nocapture
```

Before enabling classroom use, repeat the synthetic workflow on staging. Check cancellation, service failure recovery, quota metrics and release behavior. Verify browser memory, playback, [Praat source and license](../tools/pronunciation/static/README.md#build) and mobile compatibility before distribution. Compare flagged and unflagged examples across accents with the tutor before relying on the cues.
