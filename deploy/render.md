# Step 18 · Render, Neon and Cloudflare R2

Start with **staging**. Use test accounts and synthetic files. Both services use Render HTTPS addresses. The [verified mail subdomain](#teacher-invitation-email) is for sending invitations. The API allows public student registration as soon as it starts. Treat the staging URLs as public.

| Resource | Suggested name | Location |
| --- | --- | --- |
| Neon PostgreSQL 18 project | `etp-staging` | AWS Singapore |
| Private R2 Standard bucket | `etp-staging-files` | Asia-Pacific hint if offered |
| Render Web Service | `etp-api-staging` | Singapore |
| Render Static Site | `etp-web-staging` | Global CDN |
| Resend sending domain | `mail.ourenglishdesk.fyi` | Tokyo (`ap-northeast-1`) |

Use the actual names and URLs assigned to your account. Sign in to [Neon](https://console.neon.tech/), [Cloudflare](https://dash.cloudflare.com/), [Render](https://dashboard.render.com/) and [Resend](https://resend.com/domains) with MFA. Review each plan and its overage settings. R2 requires [subscription checkout](https://developers.cloudflare.com/r2/get-started/) even to use the free allowance. Keep credentials in a password manager and out of chat, screenshots, Git and the frontend.

## 1. Use the linked Neon database

Select `etp-staging` in the [Neon console](https://console.neon.tech/). Its default branch is named `production` inside the **staging project**. Keep the app's eventual production data separate. Neon runs PostgreSQL 18 in AWS Singapore. Local development and CI still default to 19.

- Neon CLI stores the link in `.neon` and the credentials in `.env.local`. Before using the CLI, exclude `/.neon` and `.env.local` from Git. Check both paths with `git check-ignore .neon .env.local`. Run `neon env pull` from the linked repository to refresh the file after rotating credentials.
- The Rust API reads `DATABASE_URL` from the process or `.env`. It does not load `.env.local` automatically. Keep local development, tests and seeds on local PostgreSQL. Do not rename or source the entire Neon file.
- For the admin command and Render, use the **direct** URL (`DATABASE_URL_UNPOOLED` in the Neon file) as `DATABASE_URL`. You can also get it under [Connect](https://neon.com/docs/get-started/connect-neon) with pooling off. Keep the original hostname and encoded credentials, set [TLS verification](https://neon.com/docs/connect/connect-securely) to `sslmode=verify-full` and preserve other connection options. The API runs migrations on startup and maintains a pool of up to five connections.

### Create the first administrator

**Staging is initialized.** [The PR #96 staging check](#staging-results-for-pr-96) confirmed all 40 SQLx migrations through [0041](../backend/migrations/0041_speaking_feedback_style.sql). The initial administrator and bootstrap audit entry were verified. Skip this section for the linked staging project.

For a fresh database, do this **before** publishing the API so the address is reserved. From the repository root on your Mac, use the same reviewed commit as the deployment. Replace the example email and display name. Paste the staging connection string and a unique administrator password only into the hidden prompts. The command applies migrations and creates the account. The subshell discards the variables on exit.

```zsh
(
  set -e
  read -rs 'DATABASE_URL?Neon staging direct URL: '
  printf '\n'
  [[ -n "$DATABASE_URL" ]] || exit 1
  export DATABASE_URL
  read -rs 'admin_password?Staging admin password: '
  printf '\n'
  printf '%s\n' "$admin_password" | cargo run --locked -p english-platform-backend -- bootstrap-admin admin@example.com "Platform Admin"
)
```

Expect `First administrator created.` If an admin already exists, check the project and use the [account recovery procedure](../README.md#recover-an-administrator-password) if needed. Keep recovery credentials off Render. For production, separate operator access from the application's database role and verify migration privileges.

## 2. Create private storage

1. In [Cloudflare](https://dash.cloudflare.com/), open **R2 Object Storage → Overview**. If prompted, review the [R2 subscription](https://developers.cloudflare.com/r2/get-started/) and [pricing](https://developers.cloudflare.com/r2/pricing/) before completing checkout.
2. Select **Create bucket**, name it `etp-staging-files`, and choose **Standard**. Select **Asia-Pacific** if available. This [location hint](https://developers.cloudflare.com/r2/buckets/data-location/) does not guarantee Singapore. Keep the public development URL (`r2.dev`) disabled and leave custom domains empty.
3. Under **Settings → Object Lifecycle Rules**, edit the existing multipart rule or add one for the whole bucket. Set [abort incomplete multipart uploads](https://developers.cloudflare.com/r2/buckets/object-lifecycles/) to one day. Leave completed files untouched.
4. Return to **R2 Overview → Account Details → API Tokens → Manage**. Choose **Create Account API token** if available, or a user token for this staging account. Name it `etp-staging-api`. Grant [Object Read & Write](https://developers.cloudflare.com/r2/api/tokens/) for **only** `etp-staging-files`. Check the scope before creating it.
5. Save the **Access Key ID** and **Secret Access Key** in a password manager immediately. The secret is shown once. Record the account S3 endpoint without a bucket path. Section 3 maps these to Render's API environment. Do not use the Cloudflare management token as an S3 key.
6. Verify the bucket is private. Wait for the [static site's HTTPS origin](#4-publish-the-frontend) before setting CORS. Keep the bucket private even after enabling browser uploads.

## 3. Deploy the API

**Existing staging service.** Open [etp-api-staging on Render](https://dashboard.render.com/). The **Events** page shows the commit and build status. Use **Logs** to diagnose failures and [check HTTPS health](https://etp-api-staging.onrender.com/api/health) after each deploy. The root URL has no homepage. The API is publicly reachable and accepts student registrations. Use synthetic data only.

### Speaking draft compatibility

[PR #107](#staging-results-for-pr-107) requires [0045](../backend/migrations/0045_part_one_review.sql) and [0046](../backend/migrations/0046_part_one_suggestion.sql). Deploy the API with both migrations before the static site. Keep API support for pending word choices (`auto_words`) and the Tools regeneration endpoint during rollback. A pre-#107 API rejects drafts with that field. Refresh older teacher tabs before editing an automatic review.

**Deploy the API first.** [PR #98](#staging-results-for-pr-98) added `transcripts` to the private JSON in `speaking_reviews.content` without a SQL migration. Older APIs reject this field when loading a draft, so teachers cannot reopen or save affected reviews through those instances.

When upgrading from a pre-#98 API, pause speaking draft writes until every serving instance supports transcript history. The new API can save this field even for an older frontend. Remove incompatible instances from traffic before resuming writes, then deploy the updated frontend.

**Keep a compatible API during rollback.** Once any draft contains `transcripts`, keep an API that supports it even if you roll back the frontend. If an older API is already serving requests, route traffic back to a compatible build and verify that a synthetic review with saved history reopens and saves.

Under **Environment**, `APP_ENV` and `PORT` are ordinary variables. The direct Neon URL, generated JWT secret and six R2 settings are in one service-specific [secret file](https://render.com/docs/configure-environment-variables#secret-files) named `.env`. Render places it in the native service root, where the backend loads it at startup. Preserve the other entries when rotating a credential. Avoid duplicating the file's keys as variables because existing environment values take precedence. Never put this file in Git or the static site.

Store local copies of R2 credentials in a password manager. Keep them out of chat, logs and Neon’s `.env.local`.

### Check a staging deployment

Use this read-only check from a terminal. Expect HTTP 200 and `"database":"ok"`. After idle periods, allow time for [Render Free](https://render.com/docs/free) to restart.

```bash
curl -fsS --max-time 120 https://etp-api-staging.onrender.com/api/health
```

The initial deploy of `360342f` also returned 401 for anonymous requests to `/api/auth/me`, `/api/admin/users` and `/api/materials/1`. The API worker processed a temporary cleanup job from Neon. Its R2 object and queue entry were both gone after the test. The later [browser checks](#5-validate-staging-and-control-costs) cover uploads through the deployed site.

### Recreate the service only if needed

In [Render](https://dashboard.render.com/), choose **New → Web Service**. Connect GitHub and grant access to the English Teaching Platform repository. Use [native Rust](https://render.com/docs/native-runtimes). Leave **Root Directory** blank so Cargo can see the workspace and lockfile.

| Setting | Value |
| --- | --- |
| Name / region | `etp-api-staging` / Singapore |
| Branch / Auto-Deploy | `main` after CI passes / **Off** |
| Instance | Free for staging |
| Build Command | `cargo build --locked --release -p english-platform-backend` |
| Start Command | `./target/release/english-platform-backend` |
| Health Check Path | Leave blank for the default TCP check. Test `/api/health` manually. |

Set the following values on the **web service only** before creating it. For a new service, generate a fresh `JWT_SECRET` with `openssl rand -hex 32` locally and save it securely. Changing it signs users out.

| Variable | Value |
| --- | --- |
| `APP_ENV` | `production` even on staging, to use production safeguards |
| `PORT` | `3000` to match the API's fixed listener on `0.0.0.0:3000` |
| `DATABASE_URL` | Direct staging Neon URL from section 1 |
| `JWT_SECRET` | Generated 64-character hex string |
| `MATERIALS_BUCKET` | Actual staging bucket name |
| `MATERIALS_DIRECT_UPLOADS` | `true` |
| `AWS_REGION` | `auto` |
| `AWS_ENDPOINT` | `https://<ACCOUNT_ID>.r2.cloudflarestorage.com` without a bucket path |
| `AWS_ACCESS_KEY_ID` | R2 Access Key ID |
| `AWS_SECRET_ACCESS_KEY` | R2 Secret Access Key |

Leave `MATERIALS_DIR`, `ADMIN_RECOVERY_DATABASE_URL`, `GROQ_API_KEY` and `OPENAI_API_KEY` unset. Select **Deploy Web Service**. The initial deploy starts on creation. Save the actual API URL. Open `https://<api-host>/api/health` and expect HTTP 200 with `"status":"ok"` and `"database":"ok"`. This checks PostgreSQL. Test R2 separately.

If startup fails, inspect **Logs** for the first error. Check the [listening port](https://render.com/docs/web-services#port-binding), Neon connection and migration permissions. Never paste full URLs containing credentials into support requests.

### Private preview notifications

Deploy the API with [migration 0039](../backend/migrations/0039_private_preview_notifications.sql) before the static site. The preview worker records the completion time and the Inbox uses the current review and attempt. No additional services or secrets are needed. Previews created before rollout stay in history without generating retrospective alerts.

### Verify automatic Part 1 review

Use a test teacher and synthetic speech in **Tools → Speaking Assessment → Speaking Part 1**. Choose **Groq · Private preview**. Saving can spend Azure and Groq quota. Use [the separate check](#verify-pronunciation-word-review) for existing reviews, Parts 2 and 3, manual or OpenAI reviews and course reviews.

1. Try a 3:00 recording. Confirm the whole recording is selected. For mixed speakers, choose **Select timestamps** and replay a learner-only section. With a 3:01 file, check that the dialog offers **Select timestamps** and **Choose after saving**. A selection over 180 seconds must block saving.
2. Save a short learner-only recording. Leave when **You can leave now** appears. Reopen from history or the private preview notification. Expect one private result, playback ready and the saved Azure evidence visible. Check the fluency and pronunciation comments and the overall practice goal against the four criteria. Scores remain teacher-entered.
3. **Reuse the current clip.** Note `pronunciation.attempts` in the teacher review response. Keep the timestamps unchanged. Correct the transcript. Under **IELTS feedback**, choose **Edit**, change one criterion and choose **Done**. Exclude a misheard word. Wait for autosave and reopen. Confirm the exclusion persists, then choose **Regenerate feedback**. Check that the edited wording survives and affected comments update. Restore the word and regenerate again. Neither update should increase the Azure attempt count.
4. **Check a new clip.** Choose **Change timestamps** and select a short learner-only interval absent from **Saved clips**. Editing timestamps alone uses no quota. Choose **Check with Azure**. Once the API sends the new clip to Azure, expect one additional attempt. After it finishes, select the original interval under **Saved clips** and choose **Use saved assessment**. The count should stay at the new total.
5. For a long recording, defer the selection. Confirm the full transcript is available at **Transcript ready · Select learner audio**. Check only the chosen clip. If a later stage fails, verify that retrying feedback reuses the assessment. Avoid intentionally exhausting the shared allowance.
6. Repeat on a physical phone. Check the dialog, playback, word controls and return from Inbox. Confirm a student cannot open the private review. Record timing and usage without copying transcripts or audio into logs.

### Verify overall feedback

[PR #94 is deployed and migration 0040 is verified](#staging-results-for-pr-94). Use synthetic accounts and speech in Tools and an active course with Groq enabled for the remaining teacher walkthrough.

1. Open a ready preview. Check pronunciation and confirm that the original overall text survives the fluency and pronunciation updates. Edit vocabulary or grammar and wait for autosave. Check the reminder on desktop and a narrow screen.
2. Choose [**Suggest update**](../docs/speaking-transcriber.md#update-overall-feedback). Confirm that the browser sends only the draft version to the overall endpoint. Check the suggestion against the four comments. Choose **Try again**, then **Keep mine**. Verify there is no new recording upload, Azure check or Inbox alert.
3. Edit a comment during generation. The old result must disappear. Simulate an interrupted request and retry. Apply a suggestion, reopen the saved draft and undo it. Type a manual correction and confirm the old undo action disappears.
4. Verify that only the owner can request suggestions. In the course, check the recording again and return the review. Verify the learner sees only the accepted feedback and no undo history. Confirm the Tools review stays private. Record the deployed commit, live quality, latency and cost before tutor validation.
5. Check that the daily count increases once per Groq request and survives edits. The limit is 10 attempts per review per UTC day. Use the local simulated provider tests to exercise exhaustion without spending the live allowance.

### Verify private review folders

**[Steps 23B.1d.7a–7d are deployed on Render staging and migration 0042 is verified](#staging-results-for-pr-100).** To repeat the schema check on staging Neon, expect one successful [0042](../backend/migrations/0042_private_speaking_folders.sql) record, both relations and all three review columns. For future rollouts, deploy the API before the matching web build. No new provider keys or worker settings are needed.

```sql
SELECT version, success FROM _sqlx_migrations WHERE version = 42;
SELECT to_regclass('public.speaking_review_folders'), to_regclass('public.speaking_folder_status');
SELECT column_name, data_type, is_nullable, column_default
FROM information_schema.columns
WHERE table_schema = 'public' AND table_name = 'speaking_reviews'
  AND column_name IN ('folder_id', 'folder_version', 'az_sync_until');
```

1. Use test accounts and disposable synthetic recordings. Open [Private review history](../docs/speaking-transcriber.md#organize-private-reviews) in Tools. Check existing reviews appear in All reviews and Ungrouped. Create and rename a test folder. Check a second teacher, a learner and course Speaking cannot see it.
2. Start a part from the folder. Check its default, override it and create another folder after selecting audio. Save manually and reopen. Check filters, titles, folder search, counts, sorting and the current location. Check keyboard operation and a physical phone.
3. Move a mixed selection, undo, drag an item to Ungrouped and drop another outside the targets. Confirm audio, timestamps, scores, drafts and alerts remain intact. Moves must make no provider requests.
4. Open deletion with a search active. Check the full count, Cancel focus, Escape and the default to keep all reviews. Move one item from a second tab before confirming. Expect a conflict. Refresh and verify folder-only removal preserves every review. Confirm that processing disables permanent removal.
5. For a folder containing **only disposable test data**, explicitly select permanent removal. Confirm the count, then check the test alerts and playback links disappear and the R2 cleanup queue drains after the five-minute grace period. Record the deployed commits, migration result and observed checks. Roll back the web client first if needed and retain the additive schema and folder data.

### Verify transcript updates

**[Steps 23B.1d.6a–6d are deployed on Render staging](#staging-results-for-pr-98).** Use synthetic speech for the remaining teacher checks. No migration, new service or key is required. Retain the existing Groq credentials and request limits. Keep a [compatible API](#speaking-draft-compatibility) on every instance that serves drafts with transcript history, including during rollback.

1. In Tools and a course, create authorized [Groq previews](../docs/speaking-transcriber.md#update-feedback-after-correcting-a-transcript) using synthetic speech. Try both feedback styles. Verify manual mode hides suggestions.
2. Paste a replacement and cancel, then replace it. Verify the original, restore and undo. Reopen after saving and check the reminder. Confirm no provider calls during edits.
3. Suggest one note. Check **Keep mine**, retry, accept and undo. Edit while waiting and verify the suggestion disappears. Test a stale tab and withdrawn permission. Confirm the saved text is protected.
4. Change two answers. Include all three text criteria in a batch. Skip one note and verify its reminder remains. Confirm pacing, pronunciation, exclusions, evidence, scores and timestamps are intact. Check a manually edited fluency comment too.
5. Review the goal from the accepted comments. Verify reapproval, optional transcript sharing, privacy after release and narrow layouts. Check Groq quality, latency and cost, including the shared daily limit. Use operation `speaking_transcript_update` for diagnostics and keep speech and student text out of logs.

### Verify feedback style

[PR #96 is deployed and migration 0041 is verified](#staging-results-for-pr-96). Use synthetic recordings for the remaining checks in Tools and a course. Existing reviews default to Standard English. No new key or service is required.

1. With synthetic speech, try [simple English](../docs/speaking-transcriber.md#choose-the-feedback-style) in Tools and an active course. Confirm the default resets per learner, manual mode hides the checkbox and the example makes no request. Check a new A2 preview and reopen it.
2. Check notes, each criterion and the practice goal. Compare the transcript with the recording. Verify the chosen style in pronunciation coaching, retries and overall suggestions. Confirm the evidence limits remain clear.
3. Edit a note and enter scores. Preview a rewrite, keep it unchanged, then preview again and apply just one change. Reopen and undo. Check both directions, narrow screens, stale drafts, approval reset and that the saved Azure assessment and exclusions remain available. Record latency, cost and errors. A preview uses one shared daily suggestion slot without another audio request.
4. Return only the approved course review. Verify the learner sees no style, discarded suggestions or private history. Confirm the Tools review stays private.

### Verify speaking notifications on staging

Use synthetic audio and test accounts within the existing provider budget. Cover **Tools → Speaking Assessment** and an active course. Record the configured preview provider and repeat when the other provider is available.

1. Open two teacher tabs. Start a [private preview](../docs/speaking-transcriber.md#private-preview-notifications) and switch to Calendar. Expect one popup across tabs. Dismiss it and confirm the item stays unread in **Inbox → Notifications**. Choose **Open preview** and confirm the correct draft opens and the unread count drops.
2. On a learner-only sample with a fractional duration such as 147.989 seconds, choose **Use whole recording** and **Check with Azure**. Check the timer and sticky indicator. Expect a navigation warning only until **You can leave now** appears. Then close both teacher tabs and return through **Inbox → Notifications → View results**. Confirm the [saved interval](../docs/azure-pronunciation.md#assessment-notifications) opens without another Azure charge or changes to teacher edits.
3. Check that the open review or its history updates inline without a duplicate popup. In **Inbox → Settings**, switch each category off separately and restore it. Only the matching items and unread count should disappear.
4. Sign in separately as a student and as another teacher. Neither should see the owner's alerts. Confirm the owner's notifications omit audio, transcripts, scores and feedback. Delete the test review and verify the alerts disappear.
5. On a failed attempt, choose **Review and retry**. Confirm the failure is visible and no new provider request starts until the teacher explicitly retries. If no failure occurs, leave this case open.

### Optional Step 23B.1c pronunciation checks

On 29 December 2026 the Render CLI showed `etp-api-staging` on the native Rust Free plan in Singapore, with automatic deploys off. The [PR #75 deployment](#staging-results-for-pr-75) passed the speech checks during build and startup. [Render’s native runtimes](https://render.com/docs/native-runtimes) include Python 3, pip and FFmpeg on Debian 12. [Free services](https://render.com/docs/free) have no shell access. Use the build and service logs to check the hosted runtime.

The [Debian 12 rehearsal](test-render-speech.sh) passed locally on Linux AMD64 as a non-root user. Both checks reported Python 3.11.2, Speech SDK 1.53.2 and FFmpeg 5.1.9. Removing the runtime disabled Azure while preserving the Groq selection in a stub API process. The [PR #73 deployment record](#staging-results-for-pr-73) covers the teacher workflow. Use the [startup troubleshooting guide](#speech-runtime-reliability) if the API is live but Azure is unavailable.

Use these two settings on the API service. Keep the repository root and native Rust runtime. Leave the frontend build command unchanged.

| API setting | Value |
| --- | --- |
| Build Command | `bash deploy/render-speech.sh install && cargo build --locked --release -p english-platform-backend` |
| Start Command | `bash deploy/render-speech.sh start` |

1. Configure `SPEECH_KEY` as an API-only secret and `SPEECH_REGION=southeastasia` for the verified resource. Leave `AZURE_PRONUNCIATION_ENABLED` unset for automatic selection. Remove a previous `false` override to use Azure. Set `SPEECH_MONTHLY_SECONDS` to the test budget in whole seconds. Preserve the existing Groq and database settings. Deploy the API through [migration 0041](../backend/migrations/0041_speaking_feedback_style.sql) before the static site. Background pronunciation checks use the existing API process and database. See the [speaking rollout](#staging-results-for-prs-88-to-92).
2. Look for `Speech runtime OK` in **both** build and startup logs. The [installer](render-speech.sh) uses [hash-locked Linux wheels](render-speech-requirements.txt) and sets `SPEECH_PYTHON` and `SPEECH_FFMPEG` automatically. The [offline check](check-speech.py) extracts exactly 32,000 PCM bytes with FFmpeg and creates the real SDK recognizer and push stream. It uses no key and sends no audio. An installation failure stops the build. A failed startup check disables Azure for that process and starts the API with its other services available.
3. Check [API health](#check-a-staging-deployment), the Groq preview and manual editing. Deploy the static site. Use synthetic audio with Azure disabled or over budget to verify that **Check pauses with Praat** loads `/pronunciation/worker.js` and `/pronunciation/praat/dist/praat.wasm` from the site origin. Verify playback after a blocked worker download.
4. Keep `SPEAKING_PROVIDER=groq`. Load the synthetic recording, select 1–180 seconds and verify that **Check with Azure** sends one check directly. After **You can leave now** appears, switch to Calendar. Verify the [notification](../docs/azure-pronunciation.md#assessment-notifications), close the tab, then return through **Inbox → Notifications → View results**. Check that the saved result opens and the unread count drops. Check accuracy, fluency and the Groq practice note. Reopen the same interval and verify no further Azure usage. Try a fourth distinct clip within budget. Confirm that a failed or quota-limited check offers Praat again. Local and staging budgets are independent and Azure counts both. Compare [Azure Monitor readings](../docs/azure-pronunciation.md#integrated-f0-test) before and after two-role checks. Verify private visibility, stale requests and release. Monitor memory and cold starts.
5. To turn off external checks, set `AZURE_PRONUNCIATION_ENABLED=false` and restart via a deploy. The original build and start commands above can run the same commit without the optional runtime. Keep the updated API and migrations in place. Older API versions depend on the retired per-clip approval fields.

For Step 23B.1d.1, check a new private Groq preview using synthetic audio. Verify [both automatic updates](../docs/azure-pronunciation.md#automatic-ielts-feedback-refinement), undo one and edit the other. Save, reload and check a different interval. Both teacher choices should remain in place with optional replacements. Confirm that opening the saved interval does not change the draft or Azure usage. Return feedback and check the student copy for reviewed comments only.

### Verify pronunciation sound details

**[Step 23B.1d.8c is deployed on Render staging and migration 0044 is verified](#staging-results-for-pr-105).** Deploy the API before the frontend. [Migration 0044](../backend/migrations/0044_pronunciation_sound_details.sql) adds a nullable `pronunciation_results.sound_details` JSONB column. Existing API replicas can still read the original evidence during rollout. Older assessments have no detailed list and need no backfill. Keep 0044 in the migration history if reverting application changes. No credentials or budget changes are needed. The offline Speech runtime check verifies IPA and five candidate sounds.

To repeat the schema check on staging Neon, expect version 44 with success, a nullable JSONB column without a default and a validated constraint matching the migration. These queries read only metadata.

```sql
SELECT version, success FROM _sqlx_migrations WHERE version = 44;
SELECT data_type, is_nullable, column_default FROM information_schema.columns
WHERE table_schema = 'public' AND table_name = 'pronunciation_results'
  AND column_name = 'sound_details';
SELECT convalidated, pg_get_constraintdef(oid) FROM pg_constraint
WHERE conrelid = 'public.pronunciation_results'::regclass
  AND conname = 'sound_details_match_cues';
```

1. Follow the [word review walkthrough](#verify-pronunciation-word-review) with synthetic speech in Tools and a course. On a new interval with replay words, confirm [**Sound details**](../docs/azure-pronunciation.md#inspect-sound-details) starts closed when available. Check keyboard navigation, phone wrapping and phrase replay.
2. Check that the wording comparison stays first and that selecting a sound leaves the included count, draft and band controls unchanged. Use the local browser tests for deterministic ties and mismatches.
3. Reopen the same interval and an older one. Check that neither costs another Azure request. Verify the student copy contains only reviewed feedback and no private sound list.

### Verify pronunciation word review

**[Steps 23B.1d.8a and 8b are deployed on Render staging and migration 0043 is verified](#staging-results-for-pr-103).** No new secret, service or backfill is required. Migration 0043 includes a database trigger so older API replicas can still release feedback and withdraw consent during a rolling deployment. Both operations clear stored word timings before the privacy constraint runs. Use synthetic speech in both Tools and a course. Start a fresh Groq preview and check an interval with a nonzero start. Confirm that word timings were saved using only a presence check, without printing words or the recording. Compare the interval with an older text-only review.

When [**Wording differs**](../docs/azure-pronunciation.md#compare-azure-and-whisper) appears, expand a row on desktop and phone, replay it, exclude one occurrence and switch to **All**. Confirm that the same occurrence has **Restore**. If the providers agree or timings are uncertain, expect the plain list. Do not spend quota trying to force a disagreement. The local classroom test uses a deterministic mismatch.

1. Use a private Groq preview with synthetic speech. Select **Review words before sending examples to Groq** and run **Check with Azure**. Verify that the initial comments stay in place until the teacher requests coaching.
2. For a result with more than 12 candidates, replay the last page. Exclude words on different pages and restore one. Check the totals and choose **Generate Groq feedback**. Review the suggested comments and protected teacher edits.
3. Reopen the same interval, confirm the choices persisted, change one and choose **Update Groq feedback**. Compare Azure usage before and after. Only the original check should consume Azure seconds. Return feedback and confirm the student sees the reviewed comments without the private evidence or exclusions.
4. If an older truncated result is available, check the quota notice. **Recheck with Azure for all words** sends audio again, replaces the old result on success and waits for review. Keep this separate from the saved-clip usage comparison.

### Backend log levels

The [PR #80 logging policy](#staging-results-for-pr-80) is live on the staging API. In **etp-api-staging → Environment**, use `RUST_LOG=english_platform_backend=info` to see all application outcomes. An unset filter also enables these events by default. If you already use a filter specific to pronunciation coaching, add `english_platform_backend=info` to see the other modules. Preserve any unrelated directives. A more specific directive can override the application level.

| Level | When it appears | Operator response |
| --- | --- | --- |
| `INFO` | A provider call succeeds, including recovery on retry. | Check the operation and elapsed time. A successful provider call alone does not confirm a database write. |
| `WARN` | An automatic retry is planned, work is busy or already underway, or a provider limits usage. Rate limits stay warnings even on the last attempt. | Look for the retry outcome. Check capacity and quota if warnings recur. |
| `ERROR` | A call fails with no retry left, credentials are rejected, or an unexpected database, worker, token or storage failure occurs. | Check the operation, provider, category and HTTP status when available. Investigate configuration or service health. |

The API records failures where their cause is known. A failed Groq comment may accompany HTTP 200 because word choices were saved. A provider rate limit may surface as HTTP 502 to the client and still produce only a warning. The HTTP middleware avoids duplicate 5xx alerts. Database lock and pool timeouts handled by the shared query helper and scheduled retries of material deletion remain warnings.

Search for `groq_pronunciation` for the coaching attempts below. Other provider calls use `operation` values `transcription`, `speaking_preview`, `pronunciation` (Azure) or `teacher_invitation`. Azure reports authentication failure as `authorization` and SDK throttling or depleted subscription quota as `rate_limit`. These diagnostics add no provider calls. Keep request data, access tokens, provider bodies and learner content out of support reports.

### Diagnose Groq pronunciation feedback

Search **etp-api-staging → Logs** for `groq_pronunciation` or the teacher’s 12-character reference. The same reference appears in the browser console on a final failure. The static site runs the interface in the browser, so the Render frontend build log will not contain those warnings. A successful HTTP response can still carry a [feedback issue](../docs/azure-pronunciation.md#if-groq-feedback-is-missing) when word choices were saved.

The [backend log levels](#backend-log-levels) apply to the API. The browser continues to issue a console warning on a final coaching failure. Each attempt records the reference, attempt number and elapsed milliseconds. Failures add the category, retry decision and provider HTTP status when applicable. For a rejected fluency comment, look for `WARN` with `retrying=true` followed by `INFO` on recovery or `ERROR` if validation fails again. Both attempts share a reference. An authorization failure produces an immediate `ERROR`.

| Log code | What to check |
| --- | --- |
| `busy`, `in_progress` | A local slot or the clip is busy. Reopen the saved assessment before trying again. |
| `timeout`, `network`, `provider_unavailable`, `rate_limit` | Look for a second attempt with the same reference. Check provider availability or usage limits if failures persist. |
| `authorization`, `request_rejected`, `too_large` | Check provider credentials and request limits. The app never silently drops included examples to fit a request. |
| `incomplete`, `invalid_response`, `invalid_pronunciation`, `invalid_fluency`, `invalid_both` | The response stopped early, could not be parsed or failed the feedback checks. Check which comment was saved before retrying. |

The API allows 30 seconds per Groq call and at most one automatic retry for transport failures, HTTP 408, 429, 500, 502–504, malformed replies or invalid comments. A provider retry delay over five seconds or an unreadable delay leaves the retry to the teacher. Before a second call, the API rechecks access, the selected revision and the active generation claim. Repeated failures leave the teacher’s existing draft available for review.

#### Validation reasons after migration 0035

For an invalid comment, look for `fluency_reason` or `pronunciation_reason` on the failed API attempt. Both can appear together. A final failure also includes these fields in the browser warning, with `none` for an unaffected field. For example, a warning with `code="invalid_fluency" fluency_reason="numeric_content" attempt=1 retrying=true` means Groq will receive a request to rewrite the pacing advice without numbers. Check the next line with the same reference for the outcome. A manual retry starts a new reference.

| Reason | What the API found |
| --- | --- |
| `missing_field`, `wrong_type`, `empty_field` | The required comment was absent, was a non-string value or contained no text. |
| `control_character`, `too_long` | The comment contained a forbidden control character or exceeded 1,000 characters after whitespace cleanup. |
| `band_reference`, `score_reference` | The comment mentioned a band or used scoring language such as a percentage. |
| `numeric_content` | A numeral appeared outside a supported exercise quantity. A score written as `85/100` also triggers this check. |

Verify with a synthetic review that a retry keeps the accepted comment and uses no additional Azure seconds. If validation fails, compare the reference and reason in the console and API log. Never paste the learner's words or the provider reply into logs to diagnose a failure.

### Speech runtime reliability

Step 23B.1d.2 changes only the offline checks. Keep the existing build and start commands, provider settings and Azure credentials. This fix requires only an API deployment. The [PR #75 deployment](#staging-results-for-pr-75) restored Azure on staging.

1. Find `Speech runtime OK` **after** `Running 'bash deploy/render-speech.sh start'`. The earlier build message and a healthy `/api/health` response alone cannot confirm the speech runtime.
2. Each FFmpeg check (version and synthetic clip decode) has 15 seconds per attempt. A timeout allows one immediate retry of that operation. A retry followed by `Speech runtime OK` needs no intervention. The entire check has a 70-second deadline and two seconds for termination. The API starts after the check, so a slow check can delay port detection.
3. Missing dependencies, invalid PCM or an FFmpeg error exit fail immediately. If installation fails, inspect the build log. If startup logs `Disabling Azure pronunciation for this process`, the API still starts with its configured preview provider and teachers can use local Praat. Check the preceding error for the failed dependency or timeout. A startup fallback lasts until a new process passes the check. Restart after a transient failure or fix the dependency and redeploy.
4. Verify a new synthetic clip in the transcriber after startup. The offline checks never send audio to Azure, consume speech quota or retry a teacher request. A successful check confirms the local tools only. Verify provider access and feedback separately.

Run `bash deploy/test-render-speech.sh` with Docker to exercise the real SDK, a deliberately stalled first version check, repeated decode timeouts, an FFmpeg error exit and missing Python. The test backend checks Groq selection and the explicit Azure override.

### Teacher invitation email

Resend verified `mail.ourenglishdesk.fyi` for outbound email. These records are already published in the Cloudflare zone `ourenglishdesk.fyi` with automatic TTL. Keep both CNAMEs **DNS only**. If you recreate the domain, compare the records with [Resend Domains](https://resend.com/domains) before changing DNS.

| Type | Name relative to the zone | Value |
| --- | --- | --- |
| TXT | `resend._domainkey.mail` | Current DKIM public key from Resend, starting with `p=` |
| CNAME | `rsend.mail` | `rsend-apne1.forge.rmta.net` |
| CNAME | `send.mail` | `send.forge.rmta.net` |
| TXT | `_dmarc` | `v=DMARC1; p=none;` (monitoring only) |

Keep all three settings together under **etp-api-staging → Environment**. Leave them off the static site. For a fresh deployment, wait until you know the frontend origin before enabling invitations. Setting only some of the variables prevents API startup.

| Variable | Staging value |
| --- | --- |
| `RESEND_API_KEY` | Private Resend sending key |
| `EMAIL_FROM` | `noreply@mail.ourenglishdesk.fyi` |
| `APP_PUBLIC_URL` | `https://etp-web-staging.onrender.com` |

When changing the sender, choose **Save and deploy**, wait for **Live**, then check [API health](https://etp-api-staging.onrender.com/api/health) and [health through the site](https://etp-web-staging.onrender.com/api/health). Both returned HTTP 200 with a healthy database and `Cache-Control: private, no-store` after the sender change on `324c3db`.

The project owner confirmed delivery from `noreply@mail.ourenglishdesk.fyi` to a second mailbox. A separate [staging test](../README.md#verify-delivery-on-staging) on 22 December 2026 used a labeled [Resend test address](https://resend.com/docs/dashboard/emails/send-test-emails) for simulated delivery.

- The staging admin API created a pending teacher and resent the invitation. Both messages contained distinct links to the staging frontend.
- In a signed-out browser, the original link showed the password form but rejected submission after resend. The replacement rejected mismatched passwords, then accepted matching passwords once.
- The teacher signed in, signed out and tried both links again. Neither could change the password. The saved password still opened the teacher workspace.
- The directory showed setup complete. A further resend returned HTTP 409. The synthetic account was disabled and its inactive status verified.

## 4. Publish the frontend

**Staging is live.** Open [the Leptos site](https://etp-web-staging.onrender.com) or select `etp-web-staging` in the [Render dashboard](https://dashboard.render.com/). Both services have automatic deploys disabled. Deploy compatible frontend and API builds from a commit that passed CI. Use the website for sign-in and the [same-origin health URL](https://etp-web-staging.onrender.com/api/health) to check the backend. The staging administrator now has a separate login from Neon. Use the staging administrator credentials saved in your password manager.

**Use synthetic data only.** Registration, login and authenticated profile retrieval passed with a temporary student, followed by a 401 without a token. The temporary account was removed. The static site header rule alone left proxied responses at `max-age=0`. The new Axum middleware sets `Cache-Control: private, no-store`. Both origins passed the health, authenticated profile and anonymous denial checks.

The staging bucket has public access disabled and a one-day multipart abort rule. Its [CORS policy](r2-cors-staging.json) allows PUT from the exact site origin. A signed test confirmed preflight 204 for staging, 403 for an unrelated origin, an exposed ETag, matching readback and deletion. Repeat with the new site origin if it changes. Keep production and staging policies separate.

### Recreate the static site only if needed

Choose **New → Static Site** with the same GitHub repository and tested commit. Leave **Root Directory** blank. Name it `etp-web-staging`, use `main`, set **Auto-Deploy** to **Off** and **Publish Directory** to `frontend/dist`. Set `SKIP_INSTALL_DEPS=true` for manual dependency installation. No API secrets belong here.

Ensure Node.js 20+ and npm are on the build PATH for the Trunk hook that stages Praat. Use this single line as **Build Command**. It installs the WebAssembly target and verifies the Linux Trunk download against the [CI checksum](../.github/workflows/ci.yml). Update the version and checksum together when CI changes. The same-origin flag makes the browser call `/api` instead of localhost.

```bash
rustup target add wasm32-unknown-unknown && curl -fsSL --retry 3 https://github.com/trunk-rs/trunk/releases/download/v0.22.3/trunk-x86_64-unknown-linux-gnu.tar.gz -o trunk.tar.gz && echo '755255661b7742c87dcf7f966d71c5b0b36cc45ab937305f3a5d297c46f5e797  trunk.tar.gz' | sha256sum -c - && tar -xzf trunk.tar.gz trunk && cd frontend && PLATFORM_SAME_ORIGIN=1 ../trunk build --release
```

1. Select **Deploy Static Site**. Copy the actual site origin, for example `https://etp-web-staging.onrender.com`. Verify that the WebAssembly file loads in the browser.
2. Under **Redirects/Rewrites**, add the following [rewrite](https://render.com/docs/redirects-rewrites) first. Use the staging API hostname below and keep both wildcards. A redirect would send the browser to a separate origin.

   | Source | Destination | Action |
   | --- | --- | --- |
   | `/api/*` | `https://etp-api-staging.onrender.com/api/*` | Rewrite |

3. Under [Headers](https://render.com/docs/static-site-headers), set `Cache-Control` to `private, no-store` for `/api/*`. Check actual responses in the browser before using sensitive data. Keep API edge caching disabled.
4. In the R2 bucket's **Settings → CORS Policy**, use [the staging policy](r2-cors-staging.json) for this site or [the template](r2-cors.json) for a new bucket. Preserve any other required rules. Set the **static site** origin, including `https://` and no trailing slash. Keep `PUT`, `Content-Type` and exposed `ETag` for [presigned uploads](https://developers.cloudflare.com/r2/buckets/cors/). Update this rule when the site hostname changes.
5. Visit `https://<site-host>/api/health`. Expect the same JSON as the API URL. HTML indicates a routing problem. Sign in as the staging administrator and verify that login POST and authenticated GET both succeed. Check that the response is private and an unauthenticated request to `/api/auth/me` fails. If methods, authorization or cache headers are lost, stop at staging and fix routing. Keep development CORS disabled.

## 5. Validate staging and control costs

### Check idle usage

Keep the [Render health check](https://render.com/docs/health-checks) on its default TCP setting. If an HTTP probe is needed, `GET /api/live` returns 204 without a database query. Use `/api/health` after deployments and when diagnosing database issues. External pings to either path can keep the web service awake.

1. Record Render workspace bandwidth, build minutes and instance hours, then record Neon compute hours and transfer. Compare equivalent periods and separate synthetic upload tests from classroom usage.
2. On a fresh frontend load, check the transferred size of the WebAssembly file in the browser network panel. Trunk runs `wasm-opt -Oz` on release builds. Keep direct lesson uploads enabled. Downloading a file still sends its bytes through Render so access can be checked each time.
3. Reload any signed-in tabs left open across a deployment. Older builds can continue polling. Leave the updated workspace open without interacting. Inbox polling pauses immediately in hidden tabs and after three minutes in an unattended visible tab. Bring the tab back or interact with the page to resume. **Refresh inbox** still works manually.
4. Close other clients and leave the API idle with an empty cleanup queue. Check the compute state in the Neon console without opening a table or running SQL. Expect [Neon Free to suspend](https://neon.com/docs/introduction/scale-to-zero) after five minutes without database activity. [Render Free](https://render.com/docs/free) can spin down after 15 minutes without inbound traffic. Allow for a cold start on the next request.
5. Check that overdue files are reclaimed after a restart. The worker checks PostgreSQL at startup and schedules the next deadline using the database clock. Committed local queue changes wake it. A six-hour fallback catches missed notifications and work left by another replica. An offline API processes overdue work when it starts again. The pool releases idle connections after about 90 seconds.

### Optional speaking provider

With the current API migrations applied, open **etp-api-staging → Environment**. For Groq, add `SPEAKING_PROVIDER=groq` and set `GROQ_API_KEY` to a fresh project key. For OpenAI, select `openai` and configure `OPENAI_API_KEY`. Save and deploy the API, then deploy the updated frontend. Keep secrets off the static site. See [provider selection and permission scope](../README.md#transcriber-api-and-deployment). Confirm the displayed name before testing with a synthetic sample.

### Staging results for PR 107

[PR #107](https://github.com/nglphucvinh/english-teaching-platform/pull/107) merged into `main` at [`8fcb21c`](https://github.com/nglphucvinh/english-teaching-platform/commit/8fcb21c29ebb9364b5b7f49765e55af20ac5816a) on 2 January 2027 at 11:00 UTC. [Main CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/53287951560). Both Render dashboards showed **Deploy succeeded | Live** for that commit.

| Render staging service | Live at (UTC) | Verification |
| --- | --- | --- |
| [etp-api-staging](https://etp-api-staging.onrender.com/api/health) | 11:03:27 | After the start command, the offline speech check passed at 11:03:23 with Python 3.11.2, Speech SDK 1.53.2, FFmpeg 5.1.9 and 32,000 PCM bytes. The API reported migrations applied at 11:03:25. |
| [etp-web-staging](https://etp-web-staging.onrender.com/) | 11:06:57 | The signed-in Part 1 form showed automatic whole-recording selection for a clip under three minutes, **Select timestamps**, the processing and cost notice and **Save private preview**. |

**Neon** · The `production` branch of the `etp-staging` project recorded [0045](../backend/migrations/0045_part_one_review.sql) and [0046](../backend/migrations/0046_part_one_suggestion.sql) at 11:03:25 UTC. At 11:19:12 UTC a read-only transaction on `neondb` matched all 45 SQLx versions and SHA-384 checksums to the [merged files](https://github.com/nglphucvinh/english-teaching-platform/tree/8fcb21c29ebb9364b5b7f49765e55af20ac5816a/backend/migrations) with zero failures. No review rows were queried.

- All seven new `speaking_reviews` columns were nullable with no defaults. The three validated checks constrain the stage, require a plan for any stage and restrict plans to private Tools Part 1 Groq previews.
- Both `inbox_previews` and `speaking_folder_status` account for the worker lease. The Inbox also uses the review stage. The private `auto_suggestion` column stores a validated response until the matching update is applied or the draft changes.

**Public checks** · At 11:19 UTC the [API](https://etp-api-staging.onrender.com/api/health) and [site proxy](https://etp-web-staging.onrender.com/api/health) returned HTTP 200 with application and database status `ok`. Both returned 204 for `/api/live` and 401 for anonymous `GET /api/auth/me` and `POST /api/tools/transcriber/0/regenerate` with an empty JSON object. The JavaScript entry point, clip helper and `english-platform-frontend-fd82a76ffedd04f7_bg.wasm` returned 200 and matched the page’s SHA-384 integrity values. The bundle included the three-minute dialog, deferred selection, regeneration and overall retry controls.

**Still open** · The form check stopped before saving. [Run the synthetic walkthrough](#verify-automatic-part-1-review) to verify live Groq and Azure processing, quota reuse, recovery and physical phone behavior.

### Staging results for PR 105

[PR #105](https://github.com/nglphucvinh/english-teaching-platform/pull/105) merged into `main` at [`6ab8b8a`](https://github.com/nglphucvinh/english-teaching-platform/commit/6ab8b8ad9cfc1435111394c69df39cc4290657c6) on 2 January 2027 at 05:54 UTC. [Main CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/53256832940). The owner confirmed the Render staging deployment of [private sound details](../docs/azure-pronunciation.md#inspect-sound-details) for Step 23B.1d.8c.

**Neon verification** · On the `production` branch of the `etp-staging` project, `neondb` recorded [migration 0044](../backend/migrations/0044_pronunciation_sound_details.sql) (`pronunciation sound details`) at 05:58:03 UTC. At 06:06:28 UTC a read-only transaction confirmed 43 successful SQLx migrations and zero failures. Every version and SHA-384 checksum matched the [merged migration files](https://github.com/nglphucvinh/english-teaching-platform/tree/6ab8b8ad9cfc1435111394c69df39cc4290657c6/backend/migrations).

- `public.pronunciation_results.sound_details` is nullable JSONB with no default. Older results can retain their original evidence without a backfill.
- The validated `sound_details_match_cues` constraint permits a null column. Otherwise it requires an array, a `cues` key in `evidence` and equal array lengths. The check covered the schema and migration history without reading assessment rows or changing data.

**Public checks** · At 06:06 UTC, [direct API health](https://etp-api-staging.onrender.com/api/health) and [health through the site](https://etp-web-staging.onrender.com/api/health) returned HTTP 200 with application and database status `ok`. Both hosts returned 204 for `/api/live` and 401 for anonymous `/api/auth/me`. The JavaScript entry point, clip helper and `english-platform-frontend-0e497ee7cc2aa91e_bg.wasm` returned 200 and matched the [staging page](https://etp-web-staging.onrender.com/) SHA-384 integrity values. The WebAssembly bundle contained **Sound details**, **Azure sound accuracy**, **Check the wording first** and the legacy **Lowest sound score** label.

**Still open** · [Run the signed-in walkthrough](#verify-pronunciation-sound-details) with synthetic speech in Tools and a course. Check phrase replay on a physical phone, saved and older assessments, quota reuse and student privacy before tutor validation.

### Staging results for PR 103

[PR #103](https://github.com/nglphucvinh/english-teaching-platform/pull/103) merged into `main` at [`03d124d`](https://github.com/nglphucvinh/english-teaching-platform/commit/03d124dc770d0ab40bfb996137a0f76cb15bfc52) on 2 January 2027 at 01:52 UTC. [Main CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/53232100925). The owner confirmed the Render staging deployment of [guided pronunciation review](../docs/azure-pronunciation.md#compare-azure-and-whisper) for Steps 23B.1d.8a and 8b.

**Public checks** · On 2 January at 02:11 UTC, [direct API health](https://etp-api-staging.onrender.com/api/health) and [health through the site](https://etp-web-staging.onrender.com/api/health) returned HTTP 200 with application and database status `ok`. Both hosts returned 204 for `/api/live` and 401 for anonymous `/api/auth/me`. The JavaScript entry point, clip helper and `english-platform-frontend-22ccb8cf4b508bdf_bg.wasm` returned 200 and matched the SHA-384 hashes in the [staging page](https://etp-web-staging.onrender.com/). The WebAssembly bundle contained **Wording differs**, **Azure heard**, **Whisper heard** and **Filter replay examples**.

**Neon verification** · The `production` branch of the `etp-staging` project recorded [migration 0043](../backend/migrations/0043_whisper_words.sql) (`whisper words`) at 01:55:47 UTC. At 02:12:18 UTC, a read-only transaction confirmed 42 successful SQLx migrations and zero failures. Every version and SHA-384 checksum matched the [migration files at the merge commit](https://github.com/nglphucvinh/english-teaching-platform/tree/03d124dc770d0ab40bfb996137a0f76cb15bfc52).

- **Storage** · `speaking_reviews.whisper_words` is nullable JSONB with no default. The validated `whisper_words_private` constraint permits 1–10,000 entries only on unreleased Groq reviews with a draft transcript and either a private preview or a request with transcription permission.
- **Cleanup** · The enabled `clear_review_whisper_words` trigger runs before updates to `released` or `allow_transcription`. Its function clears the timing track on release or permission withdrawal. Verification inspected the trigger definition and function body without changing a review or reading learner data.

**Still open** · [Run the signed-in walkthrough](#verify-pronunciation-word-review) with synthetic speech in Tools and a course. Verify live word timing, mobile playback, exclusions and release privacy before tutor validation.

### Staging results for PR 100

[PR #100](https://github.com/nglphucvinh/english-teaching-platform/pull/100) merged into `main` at [`493b876`](https://github.com/nglphucvinh/english-teaching-platform/commit/493b876ffcfd83f06f7831518a382d5b93718d61) on 1 January 2027. [Main CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/53157819578), including both Linux architectures. The owner confirmed the Render staging deployment of [private review folders](../docs/speaking-transcriber.md#organize-private-reviews) for Steps 23B.1d.7a–7d.

Public checks on 2 January 2027 at 00:07 UTC confirmed the following.

- **Health** — [Direct API health](https://etp-api-staging.onrender.com/api/health) and [health through the site](https://etp-web-staging.onrender.com/api/health) returned HTTP 200 with application and database status `ok`. Both hosts returned 204 for `/api/live` and 401 for anonymous `/api/auth/me`.
- **Frontend** — The JavaScript entry point, clip helper and `english-platform-frontend-48d9c1a2eab9d834_bg.wasm` returned HTTP 200 and matched the SHA-384 hashes in the [staging page](https://etp-web-staging.onrender.com/). The WebAssembly bundle contained **Folder (optional)**, **Search titles or folders**, **Move selected**, **Create folder and move**, **Keep all reviews** and **Delete folder only**.

**Neon verification** — The `production` branch of the `etp-staging` project recorded [migration 0042](../backend/migrations/0042_private_speaking_folders.sql) on 1 January 2027 at 15:24:08 UTC. On 2 January at 00:12:35 UTC, a read-only transaction confirmed 41 successful SQLx migrations and zero failures. Every version and SHA-384 checksum matched the [migration files at the merge commit](https://github.com/nglphucvinh/english-teaching-platform/tree/493b876ffcfd83f06f7831518a382d5b93718d61/backend/migrations).

- **Ownership** — The `speaking_review_folders` table has validated name and teacher constraints. The composite foreign key on `(folder_id, teacher_id)` requires the review and folder to have the same owner. A validated check prevents course reviews from joining folders. Both the unique name index and the membership index were valid and ready.
- **Review state** — `speaking_reviews.folder_id` and `az_sync_until` are nullable. `folder_version` is a non-null bigint with a zero default. The `speaking_folder_status` view includes synchronous checks in its busy flag and uses membership, revisions and pronunciation attempts to detect stale deletion confirmations.

**Still open** — [Run the signed-in walkthrough](#verify-private-review-folders). Include a physical phone, teacher isolation, concurrent edits, processing safeguards and R2 cleanup using disposable recordings.

### Staging results for PR 98

[PR #98](https://github.com/nglphucvinh/english-teaching-platform/pull/98) merged into `main` at [`2dbbbf3`](https://github.com/nglphucvinh/english-teaching-platform/commit/2dbbbf3b68ac45ac72c2568dc2ae358da8bbb692) on 1 January 2027. [Main CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/53148166328). The owner confirmed the deployed version. Render reported successful deployments of that commit for `etp-api-staging` and then `etp-web-staging`.

- **Startup** — After `bash deploy/render-speech.sh start`, the API logged `Speech runtime OK` at 13:59:27 UTC. This was an offline check of the speech runtime and FFmpeg.
- **Health** — At 14:19 UTC, [direct API health](https://etp-api-staging.onrender.com/api/health) and [health through the site](https://etp-web-staging.onrender.com/api/health) returned HTTP 200 with application and database status `ok`. Both hosts returned 204 for `/api/live` and 401 for anonymous `/api/auth/me`.
- **Frontend** — The JavaScript entry point, clip helper and `english-platform-frontend-6d01d4c4a42397ea_bg.wasm` returned HTTP 200 and matched the SHA-384 hashes in the [staging page](https://etp-web-staging.onrender.com/). The bundle included **Paste transcript**, **Undo transcript change**, **Preview feedback updates**, **Apply selected updates**, **Keep current IELTS comments** and **Review overall feedback next**.
- **Database** — PR #98 uses the existing private draft JSON. It adds no SQL migration. [0041 was the latest verified Neon migration for this release](#staging-results-for-pr-96).
- **Still open** — Run the [teacher walkthrough](#verify-transcript-updates) in Tools and a course. Verify live Groq quality, privacy, latency, cost and mobile usability before tutor validation.

### Staging results for PR 96

[PR #96](https://github.com/nglphucvinh/english-teaching-platform/pull/96) merged into `main` at [`77fb081`](https://github.com/nglphucvinh/english-teaching-platform/commit/77fb081be3680820f81a41b850697b5365279056) on 1 January 2027. [Main CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/53125865303). The owner confirmed the Render staging deployment of [simple English and selective rewrites](../docs/speaking-transcriber.md#choose-the-feedback-style).

- **Neon** — PostgreSQL recorded [0041](../backend/migrations/0041_speaking_feedback_style.sql) at 10:33:55 UTC. At 10:40:54 UTC a read-only transaction on the `production` branch of `etp-staging` confirmed 40 successful SQLx migrations and zero failures. Every version and SHA-384 checksum matched the [merged migrations](../backend/migrations).
- **Schema** — `speaking_reviews.initial_simple_english` is `BOOLEAN NOT NULL DEFAULT FALSE`. The validated constraint `simple_english_groq_only` permits a true value only when `speech_provider` is `Groq`.
- **Render** — [Direct API health](https://etp-api-staging.onrender.com/api/health) and [health through the site](https://etp-web-staging.onrender.com/api/health) returned HTTP 200 with healthy application and database status. The deployed `english-platform-frontend-070f8f8caac9366a_bg.wasm` contained **Use simple English for feedback (A2)**, **Preview rewritten feedback**, **Apply selected feedback** and **Undo feedback rewrite**.
- **Still open** — Run the [teacher walkthrough](#verify-feedback-style) in both workflows. Check live Groq wording, privacy, latency and cost, then assess learner comprehension in Step 23B.1e.

### Staging results for PR 94

[PR #94](https://github.com/nglphucvinh/english-teaching-platform/pull/94) merged into `main` at [`dd4505d`](https://github.com/nglphucvinh/english-teaching-platform/commit/dd4505ddfc81e42260cf881ec7f201e2c024a187) on 1 January 2027. [Main CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/53069692485). The owner confirmed the Render staging deployment of [overall feedback suggestions](../docs/speaking-transcriber.md#update-overall-feedback).

- **Neon** — At 01:42:02 UTC on 1 January, a read-only transaction on the linked `etp-staging` branch `production` confirmed 39 successful SQLx migrations and zero failures. Every version and SHA-384 checksum matched the [repository migrations](../backend/migrations), including 0036–0039. PostgreSQL recorded [0040](../backend/migrations/0040_overall_suggestion_budget.sql) at 01:35:33 UTC.
- **Schema** — On `speaking_reviews`, `overall_day` is a nullable date with no default. `overall_requests` is an integer with `NOT NULL DEFAULT 0` and a validated `CHECK (overall_requests >= 0)`. The API enforces the limit of 10 attempts per review per UTC day.
- **Render** — [Direct API health](https://etp-api-staging.onrender.com/api/health) and [health through the site](https://etp-web-staging.onrender.com/api/health) both reported a healthy service and database. The deployed `english-platform-frontend-453b0e1dfc162c9b_bg.wasm` contained **Suggest update**, **Undo overall feedback update** and the daily limit message.
- **Still open** — Run the [teacher walkthrough](#verify-overall-feedback) in both workflows. Record live Groq quality, latency and cost before tutor validation.

### Staging results for PRs 88 to 92

The owner confirmed deployment of these five changes to Render staging on 31 December 2026. Deploy the API through migration 0039 before the static site. Both Teacher Tools and course speaking reviews use the same background checks and owner-only Inbox notifications.

| Merged into `main` | Change | Migration |
| --- | --- | --- |
| [PR #88](https://github.com/nglphucvinh/english-teaching-platform/pull/88) · [`0c390f0`](https://github.com/nglphucvinh/english-teaching-platform/commit/0c390f0ff27547745f25c2f46f9446154b941be5) | Whole-recording selection, fractional end times and inline error alerts | — |
| [PR #89](https://github.com/nglphucvinh/english-teaching-platform/pull/89) · [`78bf1ec`](https://github.com/nglphucvinh/english-teaching-platform/commit/78bf1ec409d4d7e13895c06c19c3ec404f3b07ec) | Elapsed timer, progress panel, sticky indicator and navigation warning | — |
| [PR #90](https://github.com/nglphucvinh/english-teaching-platform/pull/90) · [`4459637`](https://github.com/nglphucvinh/english-teaching-platform/commit/4459637142d93ec500ab703ed85ac5001e7bc220) | Background pronunciation checks and saved results across visits | [0037](../backend/migrations/0037_pronunciation_jobs.sql) |
| [PR #91](https://github.com/nglphucvinh/english-teaching-platform/pull/91) · [`0984066`](https://github.com/nglphucvinh/english-teaching-platform/commit/0984066f21b6c13dd9136781976d14e8ad519f3b) | Pronunciation completion and failure notifications | [0038](../backend/migrations/0038_pronunciation_notifications.sql) |
| [PR #92](https://github.com/nglphucvinh/english-teaching-platform/pull/92) · [`3dcda17`](https://github.com/nglphucvinh/english-teaching-platform/commit/3dcda17aefd1693605f8b44fd024130dc5cf4ef4) | Groq and OpenAI private preview completion and failure notifications | [0039](../backend/migrations/0039_private_preview_notifications.sql) |

The [local checks](../PROJECT_STATUS.md#background-speaking-reviews-and-notifications) used simulated providers. The [PR #94 Neon check](#staging-results-for-pr-94) confirmed the checksums for migrations 0036–0039. The [staging notification walkthrough](#verify-speaking-notifications-on-staging) remains open.

### Staging results for PR 86

[PR #86](https://github.com/nglphucvinh/english-teaching-platform/pull/86) merged into `main` at [`70f655a`](https://github.com/nglphucvinh/english-teaching-platform/commit/70f655a55a7d35c758463e4b7f0ddecf50d19793) on 31 December 2026. The owner deployed it to Render staging and checked [Tools → Speaking Assessment](../docs/speaking-transcriber.md#private-assessments-in-tools). Writing Assessment remains **Coming soon**.

[Migration 0036](../backend/migrations/0036_teacher_tools.sql) lets a teacher own a recording and review without an enrollment. To repeat the check, sign in as a teacher, choose a speaking part and save a synthetic recording. Reopen it from **Private review history** and check the saved edits. A standalone review has no **Return feedback** action. Use the [course walkthrough](#verify-speaking-previews-with-two-roles) to check student access and release.

### Staging results for PR 84

[PR #84](https://github.com/nglphucvinh/english-teaching-platform/pull/84) merged into `main` at [`0c59f0c`](https://github.com/nglphucvinh/english-teaching-platform/commit/0c59f0c11aad25962078d1e24f908acb93346d57) on 31 December 2026. The owner deployed [speaking review deletion](../docs/speaking-transcriber.md#deleting-a-review) to Render staging. The feature uses the existing schema through [0035](#staging-results-for-pr-80).

- The [API](https://etp-api-staging.onrender.com/api/health) and [web proxy](https://etp-web-staging.onrender.com/api/health) returned HTTP 200 with healthy database status. The deployed `english-platform-frontend-b744e4e9bc913583_bg.wasm` bundle contained the confirmation dialog and the warning about losing student access.
- The owner confirmed that the selected row disappeared from `speaking_reviews` while the audio was still visible in R2. Cloudflare later reported that the exact object no longer existed. The elapsed time and retry count were not measured.

**If the recording still appears in R2**, allow five minutes after confirmation for authorized downloads to start. The [worker](../backend/src/materials.rs) then deletes the object and checks for absence with `HEAD`. Refresh the object details. If the object remains, check `material_cleanup` for that exact key. A future `delete_after` is the next eligible time. A claimed job can be in progress or waiting for another attempt. Failed deletion or verification keeps the job queued for a five-minute retry. If overdue, check API availability and logs, storage permissions and any remaining file references. Keep the queue entry intact.

The [local storage test](test-storage.sh) covered failure and retry. [Overdue cleanup across a Render restart](#check-idle-usage) remains open.

### Staging results for PR 80

[PR #80](https://github.com/nglphucvinh/english-teaching-platform/pull/80) merged into `main` at [`a73c621`](https://github.com/nglphucvinh/english-teaching-platform/commit/a73c6217dcd33cb8bb98bbf4d38bc12adce2ebee) on 31 December 2026 at 00:17:21 UTC. Render confirmed that the [API](https://dashboard.render.com/web/srv-dckv5c29lscs73alta20/deploys/dep-dcqpuk5g1s2s7393mi80) went live at 00:21:56 UTC and the [static site](https://dashboard.render.com/static/srv-dckvcq2fngtc739hep90/deploys/dep-dcqq0dt9el5s739qc5dg) at 00:24:33 UTC on that commit. See the [main CI run](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/52869088361).

- **Runtime and logging** — Build and startup logged `Speech runtime OK` at 00:18:48 and 00:21:53 UTC. The owner updated `RUST_LOG`. The API emitted `INFO` for database connection, migrations and server startup, confirming that application logs extend beyond pronunciation coaching.
- **Database** — A read-only Neon check confirmed that all 34 migration versions and checksums through 0035 matched the repository and every migration succeeded. [Migration 0035](../backend/migrations/0035_pronunciation_feedback_rejections.sql) ran at 00:21:54 UTC. The private `pronunciation_results.feedback_rejections` column is non-null JSONB with an empty object as its default.
- **Health and frontend** — The [API](https://etp-api-staging.onrender.com/api/health) and [web proxy](https://etp-web-staging.onrender.com/api/health) returned HTTP 200 with healthy database status. The deployed `english-platform-frontend-2a3e8ede361e3f81_bg.wasm` bundle contains both `pronunciation_reason` and `fluency_reason`.
- **Remaining checks** — Run the [word review walkthrough](#verify-pronunciation-word-review) with synthetic speech and verify Praat fallback. On the next failed Groq validation, match the browser reference to the API attempts and check the [reason and severity](#diagnose-groq-pronunciation-feedback). The deployment checks used no paid speech or feedback calls.

### Staging results for PR 79

[PR #79](https://github.com/nglphucvinh/english-teaching-platform/pull/79) merged into `main` at [`ded78b0`](https://github.com/nglphucvinh/english-teaching-platform/commit/ded78b0715de2638726fdfd5bf5e7220f1454cca) on 30 December 2026. Render reported the [API](https://dashboard.render.com/web/srv-dckv5c29lscs73alta20/deploys/dep-dcqc47qjnfac73f1al80) live at 08:37:34 UTC and the [static site](https://dashboard.render.com/static/srv-dckvcq2fngtc739hep90/deploys/dep-dcqc7ipksfps738na4l0) live at 08:44:02 UTC. Both the API and the web proxy returned HTTP 200 on `/api/health` with a healthy database.

The owner set `RUST_LOG` and confirmed that [API diagnostics](#diagnose-groq-pronunciation-feedback) captured two `invalid_fluency` attempts at 08:48 UTC under one reference. **Retry fluency feedback** succeeded on its first attempt at 08:49 UTC. PR #79 identified the rejected field only. The specific validation rule remains unknown. [PR #80](#staging-results-for-pr-80) subsequently added per-field diagnostics.

### Staging results for PR 78

[PR #78](https://github.com/nglphucvinh/english-teaching-platform/pull/78) merged Step 23B.1d.3 into `main` at [`18fdbd3`](https://github.com/nglphucvinh/english-teaching-platform/commit/18fdbd37961fb8f80fed4409f18925e9d4897d58) on 30 December 2026. [Main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/52704958727) passed. Render reported the [API](https://dashboard.render.com/web/srv-dckv5c29lscs73alta20/deploys/dep-dcqbgdrrjlhs73fqr0m0) live at 07:55:18 UTC and the [static site](https://dashboard.render.com/static/srv-dckvcq2fngtc739hep90/deploys/dep-dcqbiin40ujc73afei00) live at 07:59:15 UTC on that commit.

- **Speech runtime** — Build and startup logged `Speech runtime OK` at 07:52:48 and 07:55:16 UTC. Both offline checks produced 32,000 PCM bytes with Python 3.11.2, Speech SDK 1.53.2 and FFmpeg 5.1.9.
- **Public site** — After the frontend deploy, the [homepage](https://etp-web-staging.onrender.com/) and a fresh index served `english-platform-frontend-547c3e5dd23e63fd_bg.wasm`. It contained the review-first option, **Update Groq feedback** and the older-clip recheck action. The previous 12-example limit message was absent.
- **Health** — The [direct API](https://etp-api-staging.onrender.com/api/health) and [web proxy](https://etp-web-staging.onrender.com/api/health) both returned HTTP 200 with healthy application and database status.
- **Follow-up** — [PR #80 verification](#staging-results-for-pr-80) confirmed migration history through 0035. Run the [teacher and student checks](#verify-pronunciation-word-review) with synthetic speech and verify Praat fallback before tutor validation.

### Staging results for PR 75

[PR #75](https://github.com/nglphucvinh/english-teaching-platform/pull/75) merged Step 23B.1d.2 at [`7c0690e`](https://github.com/nglphucvinh/english-teaching-platform/commit/7c0690e77484b84499b1f5d0744758024962aff6) on 29 December 2026. Render confirmed the [API deployment](https://dashboard.render.com/web/srv-dckv5c29lscs73alta20/deploys/dep-dcpsip3tqb8s73bqud2g) went live at 14:55:56 UTC and the frontend at 15:01:27 UTC on the same commit. The owner confirmed that **Check with Azure** works and that Groq automatically updates the IELTS Speaking feedback after the assessment.

- **Build and startup** — Both logged `Speech runtime OK` on 29 December at 14:53:49 and 14:55:51 UTC respectively. Python 3.11.2, Speech SDK 1.53.2 and FFmpeg 5.1.9 produced the expected 32,000 PCM bytes offline. Neither check required a retry.
- **Follow-up** — The speech check passed again on 30 December at 01:07:40 UTC. The [API](https://etp-api-staging.onrender.com/api/health) and [web proxy](https://etp-web-staging.onrender.com/api/health) both returned HTTP 200 with healthy database status.
- **Remaining verification** — Confirm migration 0033 independently. Use synthetic speech to check [both criteria and undo](../docs/azure-pronunciation.md#automatic-ielts-feedback-refinement), saved-clip reuse, teacher edits and release. Verify the local Praat fallback separately.

### Staging results for PR 74

[PR #74](https://github.com/nglphucvinh/english-teaching-platform/pull/74) merged at `c0a91a4` on 29 December 2026. The [API deployment](https://dashboard.render.com/web/srv-dckv5c29lscs73alta20/deploys/dep-dcps2op42hec7396osd0) went live at 14:21:54 UTC. The frontend went live at 14:29:47 UTC. At that point both services ran `c0a91a4`.

- At 14:19:40 UTC the build passed the offline check with Python 3.11.2, Speech SDK 1.53.2 and FFmpeg 5.1.9. At 14:21:51 UTC `/usr/bin/ffmpeg -version` exceeded the old five-second startup limit. The wrapper disabled Azure for that API process. The logs do not establish why FFmpeg was slow.
- After the frontend deployment, the [staging site](https://etp-web-staging.onrender.com) served `english-platform-frontend-bbadbffb247796e3_bg.wasm`. The bundle contained the new Groq feedback refinement message for Fluency and coherence and Pronunciation. The direct and proxied health endpoints both returned HTTP 200 with healthy database status.
- The PR #74 API startup log showed Azure disabled for that process. No Azure request was involved in the startup error.
- [PR #75](#staging-results-for-pr-75) resolved this startup incident.

### Staging results for PR 73

[PR #73](https://github.com/nglphucvinh/english-teaching-platform/pull/73) merged Step 23B.1d into `main` at [`5ecf640`](https://github.com/nglphucvinh/english-teaching-platform/commit/5ecf640ac356bec4c05b339bb7da9dfd755e47ec) on 29 December 2026. The owner deployed it to Render staging and confirmed that the [Speaking Transcriber](../docs/speaking-transcriber.md#current-teacher-workflow) works.

- **Teacher access** — Open **Grading → Speaking transcriber**, select a course and choose **Open transcriber**. Alternatively, open **Speaking** inside the course.
- **Release scope** — [Migration 0031](../backend/migrations/0031_pronunciation_direct.sql) supports direct checks of 1–180 seconds. [Migration 0032](../backend/migrations/0032_pronunciation_results.sql) removes the per-recording cap and stores private interval results until feedback release. The monthly budget remains in effect.
- **Follow-up** — Hosted runtime checks passed with [PR #75](#staging-results-for-pr-75). Verify migration history and follow the [pronunciation checks](#optional-step-23b1c-pronunciation-checks) with synthetic speech. Record the live three-minute result, Groq note, usage before and after reopening the same interval, and mobile playback. The earlier [F0 measurements](../docs/azure-pronunciation.md#integrated-f0-test) came from the local worker.

### Staging results for PR 52

[PR #52](https://github.com/nglphucvinh/english-teaching-platform/pull/52) merged Step 23B at [`2e4a969`](https://github.com/nglphucvinh/english-teaching-platform/commit/2e4a969c918e4dc2994ba3fa2bc7693b655d7c03) on 26 December 2026 at 14:12 UTC. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51957579345) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51959353315) passed the Rust, frontend and Linux package checks on ARM64 and AMD64. The owner deployed to Render.

Checks on 27 December 2026 UTC covered both Render origins and the linked Neon staging database.

- The [direct API](https://etp-api-staging.onrender.com/api/health) and [web proxy](https://etp-web-staging.onrender.com/api/health) returned HTTP 200 with healthy application and database status. Anonymous `POST /api/courses/0/transcriber/0/preview` requests with an empty JSON object returned HTTP 401 on both origins. All four responses had `Cache-Control: private, no-store`.
- Both [the site root](https://etp-web-staging.onrender.com/) and a fresh `/index.html` served `english-platform-frontend-76b2271a4682fe99_bg.wasm`. The bundle included Groq and OpenAI labels, **Save private preview**, **Original Whisper transcript**, **Retry preview** and **Allow transcription and feedback**.
- A read-only Neon query found 28 successful SQLx migrations through 0029 and zero failures. All 28 checksums matched the repository. [0028](../backend/migrations/0028_speaking_previews.sql) added the four preview state and permission fields. [0029](../backend/migrations/0029_speaking_provider.sql) added `speech_provider` to `speaking_reviews` and `assignment_attempts`. All six columns were present.

These checks did not establish which provider is enabled on Render. No recording was uploaded and no provider request was made during this check.

### Verify speaking previews with two roles

Use the [two test accounts](#test-as-a-teacher-and-student) and an active test course. Use synthetic audio only. Confirm the [provider configuration](#optional-speaking-provider) and spending controls before any live request.

1. As the teacher, open **Grading → Speaking transcriber** and start a [new review](../README.md#speaking-transcriber). Verify the displayed provider. If no provider is enabled, verify the manual workflow.
2. Save a private preview. Check that the student cannot see the draft. With Groq, compare the original Whisper transcript with each answer. Listen for pace and pronunciation.
3. Correct an answer and a criterion comment. Wait for **Last saved**, reload, and confirm the edits persist and review choices reset. Preview and return feedback without sharing the transcript or a band. Check the student copy and confirm grades are unchanged.
4. Save a separate manual review and check the teacher can finish without AI. Verify no student prompt appears on new uploads and any earlier pending requests still wait for a response.
5. On the disposable returned review from step 3, choose **Delete**, then **Cancel**. Reopen it to confirm it remains available. Return to the list, verify the student and exercise and confirm with the red **Delete** button. Refresh the student view and verify that the review is gone and a new playback request fails. Confirm the separate manual review still opens. Allow for [delayed storage cleanup](#staging-results-for-pr-84).

### Staging results for PR 51

[PR #51](https://github.com/nglphucvinh/english-teaching-platform/pull/51) merged Step 23A at [`2fcf79a`](https://github.com/nglphucvinh/english-teaching-platform/commit/2fcf79a9785b6c2669381f1daeb542dbf5d0874f) at 09:13 UTC on 26 December 2026. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51925531539) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51926681968) passed. The owner deployed to Render.

- Both the [API](https://etp-api-staging.onrender.com/api/health) and [web proxy](https://etp-web-staging.onrender.com/api/health) returned HTTP 200, healthy database status and `Cache-Control: private, no-store`.
- Both `/` and a fresh `/index.html` referenced `english-platform-frontend-f67a45e8ff186b53_bg.wasm`. The bundle included **Speaking transcriber**, **New speaking review**, **Save private review**, **Preview feedback**, **Copy to question** and **Generate draft**.
- A read-only Neon check confirmed 26 successful migrations through 0027 (`speaking reviews`), zero failures and the `speaking_reviews` table.

These checks covered public endpoints, the deployed build and database state. The authenticated two-role walkthrough and a live provider check remain open. No student recording was uploaded. The [PR #52 deployment](#staging-results-for-pr-52) subsequently added private previews.

### Staging results for PR 50

On 26 December 2026 at 08:24 UTC, [PR #50](https://github.com/nglphucvinh/english-teaching-platform/pull/50) merged Reading and Writing practice and timed mock sections as [`9c2f80f`](https://github.com/nglphucvinh/english-teaching-platform/commit/9c2f80f5d4eb3b08421553cb3b6e89c07acff8c5). [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51920476840) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51921476333) passed. The owner reported deploying to Render.

- The [direct API](https://etp-api-staging.onrender.com/api/health) and [web proxy](https://etp-web-staging.onrender.com/api/health) returned HTTP 200, healthy database status and `Cache-Control: private, no-store`. The practice route returned 401 without a session.
- A read-only Neon check confirmed 25 successful migrations through 0026 (`practice`), zero failures, both practice tables and the `practice_status` view.
- **Static site verified.** An earlier check found the previous bundle. After the owner redeployed the frontend, both the root URL and a fresh index request returned the build last modified at 08:39:31 UTC. Both served `9a0419110a9dbf3a` with **Start mock**, **Pause practice**, **Writing self-review**, **Publish section**, **Start practice** and **Attempt submitted**.

For a separate authenticated walkthrough, use synthetic accounts to repeat the [local practice walkthrough](../PROJECT_STATUS.md#step-23-local-implementation) and confirm that formal grades stay unchanged. No classroom data was changed during the deployment checks.

### Staging results for PR 49

On 26 December 2026 UTC, [PR #49](https://github.com/nglphucvinh/english-teaching-platform/pull/49) merged as [`0c469d3`](https://github.com/nglphucvinh/english-teaching-platform/commit/0c469d3e045e93d6f701a311efa0f93e7d6e080c). The owner deployed Step 22 to Render. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51890939419) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51892158125) passed.

- The [direct API](https://etp-api-staging.onrender.com/api/health) and [web proxy](https://etp-web-staging.onrender.com/api/health) returned HTTP 200, healthy database status and `Cache-Control: private, no-store`.
- The live WebAssembly included the question bank, resource attachment and publication controls.
- A read-only Neon query confirmed 24 successful migrations through 0025 (`teaching library`).

The [two-role question and lesson walkthrough](../PROJECT_STATUS.md#step-22-local-implementation) ran locally. Live verification covered the deployment and migration. No staging classroom records were changed.

### Staging results for PR 48

On 26 December 2026 UTC, [PR #48](https://github.com/nglphucvinh/english-teaching-platform/pull/48) merged as [`60b3399`](https://github.com/nglphucvinh/english-teaching-platform/commit/60b3399081b5755832fa0dc592f30c3e8211d666). The owner deployed Step 21 to Render. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51886787952) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51887691743) passed.

- The [direct API](https://etp-api-staging.onrender.com/api/health) and [web proxy](https://etp-web-staging.onrender.com/api/health) returned HTTP 200, healthy database status and `Cache-Control: private, no-store`.
- The served WebAssembly included the controls for inline comments, practice estimate approval and comparing revisions.
- A read-only Neon query confirmed 23 successful migrations through 0024 (`ielts feedback`).

The [two-account feedback walkthrough](../PROJECT_STATUS.md#step-21-local-implementation) ran locally. Live verification covered the deployment and migration. No staging classroom records were changed.

### Staging results for PR 47

On 26 December 2026 UTC, [PR #47](https://github.com/nglphucvinh/english-teaching-platform/pull/47) merged as [`91b543b`](https://github.com/nglphucvinh/english-teaching-platform/commit/91b543bf9908839cd4f7b7da2940bdab52ace76c). The owner deployed Step 20 to Render. [PR CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51791274993) and [main CI](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51883895149) passed.

- The [direct API](https://etp-api-staging.onrender.com/api/health) and [site rewrite](https://etp-web-staging.onrender.com/api/health) both returned HTTP 200, a healthy database and `Cache-Control: private, no-store`.
- The served WebAssembly included the grading queue, next submission and saved comments controls. An anonymous request to a teacher comment route returned HTTP 401.
- A read-only check of the Neon migration history confirmed 22 successful migrations. Migration 0023 (`grading`) finished at 02:30 UTC.

The [two-role grading tests](../PROJECT_STATUS.md#step-20-local-implementation) ran locally. For a live walkthrough, use separate synthetic accounts, return a correction, resubmit it and check the queue count and comment privacy. No classroom records were changed by the deployment checks.

### Staging results for PR 45

On 25 December 2026 UTC, Render reported both [etp-web-staging](https://etp-web-staging.onrender.com) and [etp-api-staging](https://etp-api-staging.onrender.com/api/health) live at [`b88e3b2`](https://github.com/nglphucvinh/english-teaching-platform/commit/b88e3b21e21a3631187efa97bf100d8caa2da838) from [PR #45](https://github.com/nglphucvinh/english-teaching-platform/pull/45). Direct and same-origin `/api/health` requests returned HTTP 200, a healthy database and `private, no-store`. Neon confirmed migration 0022.

Separate teacher and student browser sessions used synthetic work and the live API. Both roles saw **Last saved** and recovered the same values after a reload and after signing out and back in.

| Check | Observed result |
| --- | --- |
| Student homework | A stale second tab retained its edits, warned of a conflict and disabled submission. **Load saved draft** restored the newer text. |
| Timed writing quiz | Five extra minutes extended a 30-minute quiz to 35 minutes. The answer and original deadline survived recovery. Both teacher queues stayed empty until submission. |
| Teacher feedback | The homework comment, 87/100 and correction request recovered together. The quiz comment, 4/5 and indicative band 6.5 also recovered. The student saw the feedback and scores only after return. |
| Correction | A new attempt opened blank. Reload restored its saved text alongside the original scored submission. Submitting preserved both attempts and opened a fresh teacher review. |
| Draft lifecycle | Read-only checks scoped to the test course found only `answers` and `homework` before submission, only `grade` and `review` during grading, then zero drafts before archive. |

The [two-account walkthrough](#test-as-a-teacher-and-student) also passed. The enrolled learner saw the published lesson only after activation. Renaming preserved the open assignment form and updated the calendar course choice. The teacher used the assignment for the recovery test and discarded the calendar form. Archiving removed the course from the learner’s library. Both temporary accounts signed out and were disabled. The staging admin API confirmed both were inactive. The existing preview accounts were untouched.

### Staging results for PR 41

On 23 December 2026 UTC, [PR #41](https://github.com/nglphucvinh/english-teaching-platform/pull/41) brought the IELTS Classroom redesign to staging. [PR checks](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51289937008) and [main checks](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51291048420) passed. Only the static site needed a deployment. The API contract and database schema stayed the same.

| Render service | Revision on 23 December | What changed |
| --- | --- | --- |
| [etp-web-staging](https://etp-web-staging.onrender.com) | [`a35b3d0`](https://github.com/nglphucvinh/english-teaching-platform/commit/a35b3d0bf9d31e7c35b138f89852808ef9124f47) | New sign-in page, teacher and student workspaces, course navigation and calendar updates |
| [etp-api-staging](https://etp-api-staging.onrender.com/api/live) | [`2a1d3d1`](https://github.com/nglphucvinh/english-teaching-platform/commit/2a1d3d141f1f6ff3b0d5d8f495deebfa75a30d18) | Existing API from PR #40 |

**Live checks.** Chrome loaded the sign-in page, JavaScript, WebAssembly and classroom image. The registration and password visibility controls worked on the mobile layout. The site returned HTTP 204 for `/api/live`, which checks routing and process liveness without querying Neon.

**Simulated accounts.** Chrome used the deployed frontend with simulated API responses for teacher and student workflows. Checks covered assignment drafts after course edits, delayed activation while switching courses, and calendar refresh with an unfinished reschedule. The [two-account walkthrough](#test-as-a-teacher-and-student) below covers the separate check against the live API.

### Staging results for PR 40

On 22 December 2026, [CI passed](https://github.com/nglphucvinh/english-teaching-platform/actions/runs/51086004065) for [`2a1d3d1`](https://github.com/nglphucvinh/english-teaching-platform/commit/2a1d3d141f1f6ff3b0d5d8f495deebfa75a30d18) from [PR #40](https://github.com/nglphucvinh/english-teaching-platform/pull/40). We manually deployed that commit to the API and then the static site. Both reported **Live**. Render and Neon stayed on their free plans. No migration was required.

| Check | Observed result |
| --- | --- |
| First WebAssembly download | With `Accept-Encoding: br`, the response fell from 1,942,154 to 951,668 bytes (51% smaller). Compare the transferred bytes for the same encoding on each release. |
| Browser | The sign-in screen loaded. Reloading an older teacher tab loaded the new build and preserved the session. |
| API and site rewrite | Both hosts returned 204 for `/api/live`, 200 with a healthy database for `/api/health` and 401 for anonymous `/api/auth/me`. All six responses used `private, no-store`. |
| Idle database | With the cleanup queue empty and the updated teacher tab open, Neon reported `idle`. One `/api/live` request returned 204. Neon still reported `idle` on the next check. |

The 51% reduction applies only to the WebAssembly file. Measure total bandwidth and compute over comparable periods. Include homework, audio and private downloads in the traffic estimate. Cold starts, memory, temporary disk usage and cleanup after a staging restart still need testing.

### Test as a teacher and student

Preview Teacher and Preview Student are separate from the disabled upload test accounts. Both signed in through the site’s API and returned the expected role and an empty course list when created. Use the credentials shared privately for staging.

1. Open [staging](https://etp-web-staging.onrender.com) in a normal window for the teacher and a private window for the student. Use synthetic content and a unique course title.
2. As the teacher, choose **Courses → New course**, enter the title and select **Create draft course**. In **Students**, enter the preview student’s exact email and choose **Enroll student**.
3. Choose **Lessons → New lesson**, enter sample content and select **Create draft lesson**, then **Publish lesson**. Reload the student window and confirm the draft course is absent from **My courses**.
4. As the teacher, choose **Activate**. Reload the student window, open the course title and expand the published lesson. Confirm the objectives and instructions match.
5. As the teacher, choose **Assignments → New assignment** and type a sample title. Use **Edit** in the course header to rename the course and **Save changes**. Confirm the assignment title is still present. Choose **Cancel** in the assignment form to discard the test draft.
6. Open **Calendar**. If prompted, save any unfinished work and choose **Refresh calendar**. Open **New event**, check that the renamed course is available and choose **Discard**.
7. Return to **Courses**, open only the test course and choose **Archive → Confirm archive**. Reload the student window and verify that the course is hidden. Archiving preserves the course records.

### Previous staging checks

**22 December 2026 staging results.** Chrome verified sign-in, session reload and sign-out for an administrator, teacher and student. The teacher attached a synthetic PDF directly to R2 and published the lesson. The upload carried no platform authorization header. The enrolled student downloaded identical bytes. An unenrolled student could not open the file. Removing enrollment immediately blocked the original student.

The same-origin API checks covered user administration, role restrictions, course creation and edits, enrollment, activation, homework submission, grading, progress, calendar visibility and attendance. The test lesson was unpublished, the PDF removed and the course archived. The three synthetic accounts were disabled and their sessions rejected. Audit history was retained. A read-only Neon check confirmed no active enrollment or file attachment for the course. The worker cleared the file deletion job after the five-minute delay.

**PowerPoint and interruption checks.** Both Chrome and the API rejected a file one byte above 200 MiB. At exactly 200 MiB, three simulated connection resets on part two produced a retry message without attaching a partial file. Choosing the file again started a fresh upload. One more simulated reset on part two recovered automatically. Chrome sent 25 successful 8 MiB parts to R2 in the restarted upload without the platform bearer token. The new upload took about 12 minutes on the test connection. The lesson contained one deck. The enrolled student downloaded all 209,715,200 bytes with a matching SHA-256 digest. Anonymous, unenrolled and revoked requests were denied.

**Attachment and recording checks.** In a separate class, the teacher attached a PDF and the student submitted a 9 MiB PowerPoint file. Both downloads matched the originals by SHA-256. The student also recorded 3.54 seconds of generated tones in Chrome through a virtual microphone with permission granted for the staging origin. Preview, submission, student replay and teacher playback all passed. Both roles retrieved identical recording bytes. Anonymous, unenrolled and revoked sessions could not retrieve the files. No transcription was requested.

The first 101 MiB homework test stopped after the test runner waited 260 seconds. It left no submission. In a separate class with a longer wait, the same file took about 7 minutes 45 seconds to upload through Render. Chrome submitted it once. The teacher’s download matched by SHA-256. Anonymous access and access after enrollment removal both failed as expected. Transfer times reflect the test connection.

All three upload test courses were archived. All eight accounts from those upload tests were disabled and their sessions rejected. Neon showed no active enrollments, attached lesson materials or outstanding cleanup jobs for these courses after the worker processed both interrupted uploads and the removed deck. The teacher PDF, two homework decks and recording remain linked to archived work in private storage (about 110 MiB).

Chrome used a virtual input device for this check. Test physical microphone permission, denial and recording on the intended devices before launch. Submitted homework and recordings remain in private storage after archiving a course. Use synthetic fixtures until a retention policy is in place.

**Repeat after a deployment.** Expect HTTP 204 for liveness, 200 for database health and 401 for an anonymous profile request. Check for `Cache-Control: private, no-store` on both hosts. Run this before the idle test because the health check queries PostgreSQL.

```bash
for host in etp-api-staging.onrender.com etp-web-staging.onrender.com; do
  for path in live health auth/me; do
    echo "$host/api/$path"
    curl -sS --max-time 120 -D - -o /dev/null "https://$host/api/$path" |
      grep -Ei '^(HTTP/|cache-control:)'
  done
done
```

- Create a test teacher and two students. Enroll only one. Publish a lesson, download as the enrolled student, then remove enrollment and retry. The other student must never be able to download it. Verify edits and deletes too.
- Test a synthetic deck over 100 MB, an interrupted part, the 200 MiB boundary and course quotas. Confirm browser PUTs go to R2 without the platform bearer token. Check [upload requirements](../README.md#private-lesson-storage) and verify cleanup after restart.
- Test homework attachments separately, including a large file. Record, submit and privately play sample audio over HTTPS. Homework, audio and authorized downloads still pass through Render. Check for proxy size limits, timeouts, memory pressure and temporary disk usage. Keep transcription off unless explicitly approved.
- Review [Render bandwidth](https://render.com/docs/outbound-bandwidth), build minutes, [Neon usage](https://neon.com/pricing) and [R2 storage and requests](https://developers.cloudflare.com/r2/pricing/). Configure alerts and available spending controls. R2 free egress does not cover Render traffic. Free quotas can lead to charges or suspension.

## 6. Prepare production separately

Keep production disabled until the [launch checklist](../checklist.md#step-18--production-deployment) passes. Render recommends paid compute for production. Confirm budget, retention, upload scanning and the production domain. Repeat setup with separate production resources, credentials, admin, CORS and HTTPS checks.

- **Recovery drill.** Pause all writers including cleanup. Take a logical PostgreSQL dump over a direct connection and copy the matching private R2 objects with their keys intact. Store encrypted copies off-provider with a checksum manifest and the commit ID. Restore into a fresh isolated Neon project and bucket. Verify row counts, file contents, accounts and denied access. The [VM snapshot script](snapshot.sh) assumes Compose and a local database. A managed-service recovery procedure still needs to be tested.
- **Release.** Limit deploy access, require approval of a CI-tested commit and use [manual deploys](https://render.com/docs/deploys) for the API first, then the frontend. Verify each service's commit ID. Keep the GitHub VM variable `PRODUCTION_ENABLED` unset or false. GitHub's VM approval does not gate Render deploys.
- **Rollback.** Record the previous working commits. Before reverting either service, check [speaking draft compatibility](#speaking-draft-compatibility). Keep the API compatible with all saved drafts. Redeploying code leaves PostgreSQL and R2 unchanged. For incompatible data changes, stop writes and use the rehearsed restore before switching traffic.
