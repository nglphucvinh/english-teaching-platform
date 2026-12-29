# Step 23B.1b — Public Static Space with Praat WebAssembly

**27 December 2026** · Published and verified in signed-out Chrome. [PR #59](https://github.com/nglphucvinh/english-teaching-platform/pull/59) merged the pilot on 28 December UTC. [Pause Lab](https://nglphucvinh-ielts-pause-lab.static.hf.space/) runs entirely in the browser on a [free Hugging Face Static Space](https://huggingface.co/docs/hub/spaces-overview). A public visitor can select a long gap, a short gap or digital silence. There is no upload field, student data, microphone, login or remote inference. The host serves assets and may log normal page requests. Keep the [Docker fallback](#docker-fallback) separate.

## Browser experiment

[Generated controls](static/src/controls.js) are byte-identical to the three Python tone controls. A module worker loads the pinned Praat WebAssembly package from the Space, with the large WASM file served by Hugging Face’s CDN, measures internal quiet intervals and clears Praat objects after each run. The analysis uses [the Python benchmark settings](space/acoustics.py). Leading and trailing silence are excluded. The app withholds an observation on all-silent input. A quiet interval can reflect normal thinking time and carries no score.

Use Node.js 20+ and a local Chrome installation. Run from the repository root.

```sh
cd tools/pronunciation/static
npm ci --ignore-scripts
npm test
# Optional comparison when the original ten WAVs and report are available locally
npm test -- --voices
python3 -m http.server 7860 --bind 127.0.0.1 --directory dist
```

Open [Pause Lab locally](http://127.0.0.1:7860). Keep the volume low. The optional comparison checks hashes against [the original controls](space/fixtures.json) and `../.local/report.json` before passing the ten synthetic WAVs directly into the browser worker through Playwright. It expects the original benchmark bytes. A different voice release may produce different hashes. Keep voice fixtures and reports local.

### Results on 27 December

| Check | Observed in local Chrome 159 on Apple Silicon |
| --- | --- |
| Inserted 1.00 s gap | 1.025–1.985 s, matching Python at millisecond precision |
| Short gap and silence | No marker at 0.10 s with a 0.25 s threshold. Silence withheld. |
| Ten voice controls | All eight interval lists and both silence decisions matched [Step 23B.1a](README.md). |
| Timing from one local run | 298 ms from navigation to first result over loopback. 24–37 ms for each non-silent voice analysis. |
| Browser checks | Play, switch while playing, 320 and 375 px layouts, no new requests when switching, blocked WASM download followed by successful retry. |
| Deployment build | Clean install from just the ten published source files produced identical assets to the tested build. About 24 MiB uncompressed. |

### Live verification

[Public Space](https://huggingface.co/spaces/nglphucvinh/ielts-pause-lab) · [Published revision](https://huggingface.co/spaces/nglphucvinh/ielts-pause-lab/commit/a49c7e3921dd99695281019eb8a3dcf687f4bdd2) · [Direct app](https://nglphucvinh-ielts-pause-lab.static.hf.space/)

On 27 December 2026 the Hub reported `RUNNING`. Signed-out desktop Chrome returned the same 1.025–1.985 s marker, ignored the short gap and withheld for silence. Playback advanced and switching samples required no HTTP requests. The 24,665,614-byte WASM file redirected to Hugging Face’s CDN. One visit needed the runtime’s fallback download. A subsequent fresh visit measured 21.5 s to first result and 20.1 s on reload. The Hub embed took 26.2 s and a 375 px Chrome viewport took 25.1 s. Both passed all controls and playback with no additional app requests when switching. A simulated download failure displayed the unavailable state and Retry restored the correct result. The SHA-256 digest of the served runtime matched the pinned local copy. These are individual network observations. Check physical mobile memory and startup time before classroom rollout. [Step 23B.1c](../../docs/azure-pronunciation.md) reuses the pause analysis and pinned runtime in a separate, same-origin Leptos worker. The public Space remains synthetic only.

## Publish the Static Space

1. Create a dedicated blank **public Static HTML** [Space](https://huggingface.co/new-space). Select the static SDK. No Docker hardware, paid compute or Space secrets are required. Keep the [configuration](static/README.md) pointed at `dist/index.html`. The first hosted build required credits and returned `CONFIG_ERROR`. Leave `app_build_command` unset and build locally.
2. For CLI publication, use a [fine-grained token](https://huggingface.co/docs/hub/security-tokens) with write access limited to the new Space. Sign in via the CLI prompt on your computer. Do not add credentials to this repo, the Space, browser code or chat. A read token can inspect the target but cannot publish.
3. Run `npm ci --ignore-scripts` and `npm test` in `tools/pronunciation/static/` to regenerate and check the build. From `tools/pronunciation/` use the [isolated pilot environment](#reproduce-docker-locally) with the tested `huggingface_hub==0.36.0` and run `python publish_static.py` to preview the allowlist. The benchmark dependencies have since changed. Review the [upstream license and source](static/README.md#build). The publisher checks six built app files against their sources and four runtime files against pinned hashes.
4. Run `hf auth login` and then `python publish_static.py --publish OWNER/NAME`. A fresh install accepts a blank repository or the verified default HTML and CSS starter pair. For an existing pilot, first review the current revision, then append `--update-from FULL_COMMIT_SHA`. The commit must match the inspected revision. Publish only the ten source and ten prebuilt files. Keep tests, WAVs, Python, Docker and credentials out of the Space.
5. Verify the anonymous URL, module and WASM loading, controls and retry behavior in the embedded and direct page. Check the network panel for audio transfers, test a cold mobile visit and record the Space URL, revision and results in [project memory](../../PROJECT_STATUS.md#step-23b1b-public-static-space-pilot).

A browser failure should leave ordinary playback and manual review available. The optional fallback below has separate hosting and permission requirements.

## Docker fallback

- [The Docker Space](space/) runs one non-root Uvicorn worker on port 7860. It uses the [same Praat function](space/acoustics.py) as the benchmark. It needs no model weights, speech provider, database, external synthesis or persistent volume. [Praat-Parselmouth](https://pypi.org/project/praat-parselmouth/) lists GPLv3+. Retain license notices and review source distribution obligations before sharing images or integrating elsewhere.
- The [allowlist](space/fixtures.json) contains SHA-256 hashes of the [three generated controls](controls.py) and the ten original Step 23B.1a WAVs. Only exact matches reach Praat. The standard header is 44 bytes followed by 16 kHz mono signed PCM16. A different voice version or WAV encoder may change hashes. Keep the allowlist fixed. Use the portable controls for hosted checks.
- The service processes bytes in memory and disables access logs. It has no audio files, transcript, grades or student identifiers in its response. A rejected upload still reaches the host. **Never send learner audio**, even for a rejection test. Provider logging and deletion require separate verification. The Rust API, Render settings and teacher workflow are unchanged.

| Request | Expected behavior |
| --- | --- |
| `GET /health` | Returns `200` when ready. Missing or invalid `PILOT_TOKEN` gives `503`. |
| `POST /v1/pauses` | Send raw `audio/wav` with `X-Pilot-Token`. Expect `{"status":"ok","internal_gaps_s":[[1.025,1.985]]}` for the long tone gap. Times are in seconds from clip start. |
| Silent control | `200` with `{"status":"withheld","reason":"silence"}`. A short gap yields an empty list. |
| Rejected input | `401` for bad authentication, `415` for wrong media type, `413` above 320,044 bytes, `422` for unrecognized content, `408` on a ten-second body timeout. |
| Unavailable | Treat service failures or capacity limits as unavailable. No retries with personal audio or fallback provider. |

### Reproduce Docker locally

Use Python 3.12 and Docker. The smoke client needs only the standard library. Run in a disposable shell from the repository root.

```sh
cd tools/pronunciation
docker build --platform linux/amd64 -t etp-pause-pilot:local space
export PILOT_TOKEN="$(openssl rand -hex 32)"
docker run --platform linux/amd64 --rm -d --read-only --cap-drop ALL \
  --security-opt no-new-privileges --cpus 2 --memory 512m \
  -p 127.0.0.1:7860:7860 -e PILOT_TOKEN --name etp-pause-check etp-pause-pilot:local
# Wait for startup before running the checks.
python3.12 pilot.py smoke
docker logs etp-pause-check
docker stats --no-stream etp-pause-check
docker diff etp-pause-check
docker stop etp-pause-check
unset PILOT_TOKEN
```

For unit tests or installation use the benchmark virtual environment, or install only the pilot dependencies in a separate environment under the ignored `.local/` directory. From `tools/pronunciation/` run

```sh
python3.12 -m venv .local/pilot-env
source .local/pilot-env/bin/activate
python -m pip install -r space/requirements.txt huggingface_hub==0.36.0
python -m unittest -v test_pilot
```

### Docker measurements

On Apple Silicon running the Linux AMD64 image under OrbStack, both long-gap calls found 1.025–1.985 s for an inserted 1–2 s gap. They took 48 and 54 ms over loopback. A separate pass over the ten pinned local voice fixtures matched the original report for all eight interval lists and both silence decisions. The container used about 103 MiB at the end of the run. Logs showed startup only. The filesystem diff showed OrbStack certificate changes and no audio or application files. These measurements exclude hosted routing, queues and wake-up.

### Optional private Docker hosting

1. Confirm account entitlement and budget first. [Hugging Face's plan and visibility rules](https://huggingface.co/docs/hub/spaces-overview) currently require a paid plan to create a Docker Space. CPU Basic has no hourly hardware fee. Protected visibility still exposes the running app publicly. If no eligible account is available, keep testing locally.
2. Use a dedicated **private** [blank Docker Space](https://huggingface.co/docs/hub/spaces-sdks-docker) on CPU Basic without persistent storage. Check collaborators and provider retention settings. Set `PILOT_TOKEN` as a Space **secret** using a fresh random 64-character hex value. Keep it in a password manager. Never reuse the HF token or a teaching platform credential.
3. In the activated local environment sign in using `hf auth login` with a token scoped to write this Space. Run `python pilot.py install --space OWNER/NAME` once. The installer checks visibility, SDK, hardware and storage. It accepts only a blank repository with at most a README and Git attributes, replaces the template README and uploads seven named files against the inspected revision. It cannot create a Space, switch hardware or change visibility.
4. Wait for the build. Switch to a read token scoped to this Space using `hf auth login`. Load the matching `PILOT_TOKEN` into your local environment from the password manager. Run `python pilot.py smoke --space OWNER/NAME` and then `unset PILOT_TOKEN`. The client uses the Hub's HTTPS Space host, follows no redirects, checks anonymous denial before sending credentials, then tests the application token and portable samples. Stop on unexpected access, redirects or errors.
5. Record the resource tier, build time, [wake-up after sleep](https://huggingface.co/docs/hub/spaces-gpus#sleep-time), repeated warm timings, queue and quota limits, and behavior during restart or overload. Inspect application and platform logs, temporary storage and deletion after restart. Pause the Space when finished, remove the pilot secret and revoke dedicated tokens. Record any remaining retention or billing issues in the [checklist](../../checklist.md#step-23b1b--public-static-space-pilot).

Do not connect student uploads. Any future use of a remote analyzer requires separate permission for that processor. Never switch automatically when a browser cannot run WebAssembly. Tutor validation and scoring remain separate milestones.
