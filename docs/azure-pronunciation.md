# Azure Pronunciation Assessment for the Speaking Transcriber

**Step 23B.1c · In development locally · 29 December 2026**. The [integrated F0 test](#integrated-f0-test) passed on the development Mac. Azure becomes the primary pronunciation check when credentials and runtime are configured. Praat is the fallback for pause timing. Render has not changed.

## Teacher workflow

1. Use **Save private preview** as usual. Groq transcribes and drafts feedback. OpenAI stays selectable. Azure never runs automatically.
2. Open the private editor, load the recording and expand **Pronunciation · Private listening checks**. Choose the start and end in seconds or use the current playback position. Play the selection and confirm it contains only the learner. Select 1–60 seconds.
3. **Ask for Azure permission** makes the original recording and questions available to the assigned student. Check that the student may hear the whole file first. The student can listen to the selected interval, leave it unapproved, allow it or withdraw separately from transcription. A new selection needs new permission.
4. Choose **Refresh permission**, then **Check with Azure**. Confirm the speaker before each transfer. Only the selected audio goes to Azure. Click a suggested word to replay it in context. No flags does not imply flawless speech. Listen before writing any comment.
5. When Azure is unavailable, permission is missing, a check fails or the quota is exhausted, the fallback appears. Choose **Check pauses with Praat** or listen manually. Praat runs in a browser worker using the same [pause detector](../tools/pronunciation/static/src/analysis.js) as Pause Lab. It loads about 25 MB on first use, decodes recordings up to 20 minutes locally and marks internal quiet intervals of at least 0.25 seconds. Unsupported codecs, silence or worker failures leave playback and editing available. No classroom recording goes to Hugging Face or Docker.

For “What kind of clothes do you usually wear?”, the question belongs in the existing exercise and feedback workflow. Send Azure only the selected learner audio. A spontaneous answer has many valid wordings. Use **unscripted** assessment with an empty reference. Never use the exercise questions, a model answer or an unverified Whisper transcript as a script. Reserve scripted mode for a separate read-aloud exercise with an exact passage.

For example, a candidate marker could say “Replay 00:12–00:14 and check whether ‘comfortable’ was clear.” The teacher should verify the word against the audio. Recognition mistakes, accent variation and pauses for thought can all be misleading. Suppress uncertain or missing findings. **Never convert Azure scores to IELTS bands**, average them into the four criteria or release raw diagnostics. Scoring experiments remain in Step 23C.

## Local test result

On 29 December 2026, Speech SDK 1.53.2 assessed the pinned 3.327-second synthetic Samantha clean answer in unscripted English (en-US), with phoneme detail enabled and prosody disabled. Azure returned accuracy 98/100, fluency 99/100, nine words with scores and timings, and 37 phonemes. This confirms one short request worked. It establishes neither classroom accuracy nor an IELTS band. No learner recording was used. The local prompt kept the key in memory only. Verify quota consumption separately in Azure.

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

Use the [development database and API](../README.md) with synthetic recordings only. Install Node.js 20+ and npm for Trunk. The API applies [migration 0030](../backend/migrations/0030_pronunciation.sql) even when Azure is off. Existing recordings start without Azure permission.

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

In a separate terminal run `cd frontend && trunk serve`. Stop the API to end the temporary session. Leave `AZURE_PRONUNCIATION_ENABLED` unset for automatic selection. To disable Azure explicitly, set it to `false` and restart. An explicit `true` is still supported. Invalid override values disable Azure. A missing key, invalid region format, missing executable path or out-of-range budget disables the provider. Bad credentials or an SDK import failure can still consume an application attempt. Keep both paths and all credentials on the server. Use the separate [Render build and startup checks](../deploy/render.md#optional-step-23b1c-pronunciation-checks).

## API and privacy

All routes are relative to `/api/courses/{course}/transcriber/{id}`. Read the current `pronunciation` object from the review before changing state. Its permission version is independent of transcription permission and draft edits.

| Action | Method and path | JSON body | Success |
| --- | --- | --- | --- |
| Teacher selects a clip | `PUT /pronunciation` | `{"version":0,"start_ms":1200,"end_ms":3700}` | New permission version |
| Student grants or withdraws | `PUT /pronunciation/consent` | `{"version":1,"allow":true}` or `false` for the allow field | Review ID |
| Teacher checks the clip | `POST /pronunciation` | `{"version":2,"attempts":0,"learner_only":true}` | HTTP 200 with `{"cues":[{"word":"comfortable","start_ms":1300,"end_ms":1600}]}` or an empty list |

- [Axum](../backend/src/pronunciation.rs) resolves the private recording and checks the teacher, student, enrollment, grant, selection, attempt count and unreleased review before decoding, before dispatch and before returning cues. Withdrawal blocks further checks and invalidates late responses. It cannot recall audio already sent or erase cues already seen. Release clears the grant and interval.
- FFmpeg reads a temporary file and extracts [16 kHz mono signed 16-bit PCM](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/how-to-use-audio-input-streams) from WAV, MP3, M4A or WebM. Invalid lengths and digital silence fail before dispatch. Only that PCM goes to the [Python worker](../backend/src/azure_speech.py). It uses [continuous recognition](https://learn.microsoft.com/en-us/python/api/azure-cognitiveservices-speech/azure.cognitiveservices.speech.speechrecognizer?view=azure-python) for unscripted `en-US` with phoneme detail and prosody disabled.
- Final results yield up to 12 `Mispronunciation` replay candidates. Convert [100 ns ticks](https://learn.microsoft.com/en-us/azure/ai-services/speech-service/get-speech-recognition-results) to recording-relative milliseconds. Discard canceled or invalid output. Cues remain in the teacher view only. No new transcript, raw provider response, score or cue is stored in the database or forwarded to Groq.
- The database reserves rounded-up seconds before sending, including failed or timed-out attempts. `SPEECH_MONTHLY_SECONDS` accepts 1–18,000, defaults to 15,000 and resets by UTC calendar month. It cannot track other apps using the resource. Use the same configuration on all replicas. One in-flight check uses a 120-second lease with a 100-second worker deadline. Each recording allows three dispatches across all selections. Busy or exhausted requests return 429. Stale permission or attempts return 409. Retry explicitly after checking the current state.

## Verification

With local PostgreSQL configured as in the [README](../README.md), run the offline tests from the repository root. The Debian 12 check requires Docker and downloads system packages and the pinned SDK. It uses no Azure credentials. The browser check requires Chrome and a development build pointing at localhost. It uses generated tones, a temporary database and a simulated Azure provider.

```sh
python3 -B -m unittest discover -s backend -p test_azure_speech.py
bash deploy/test-render-speech.sh
cargo test --locked -p english-platform-backend pronunciation
(cd tools/pronunciation/static && npm ci --ignore-scripts)
(cd frontend && trunk build)
cargo test --locked -p english-platform-backend pronunciation_browser -- --ignored --nocapture
```

Before enabling classroom use, repeat the synthetic workflow on staging. Check cancellation, service failure recovery, quota metrics and release behavior. Verify browser memory, playback, [Praat source and license](../tools/pronunciation/static/README.md#build) and mobile compatibility before distribution. Compare flagged and unflagged examples across accents with the tutor before relying on the cues.
