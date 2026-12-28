# Step 23B.1a — Local pronunciation benchmark

This experiment asks whether a teacher could use the analysis to find short passages worth replaying. It uses only a synthetic answer to the [fashion exercise](../../docs/speaking-transcriber.md#example-review). It leaves the Rust application, Render deployment and teacher grading workflow unchanged.

## Run on macOS

Use Python 3.12 and the locally installed Samantha and Daniel voices. The first two setup commands after activation install packages and fetch about 1.6 GiB of model files. Allow additional space for PyTorch, dependencies and caches. No database, student accounts or API keys are required.

```sh
cd tools/pronunciation
python3.12 -m venv .venv
source .venv/bin/activate
python -m pip install -r requirements.txt
python models.py
python fixtures.py
python -m unittest -v
python benchmark.py
```

The [model manifest](models.json) records the exact revisions and SHA-256 checksums. Model setup uses `curl` over HTTPS. Each worker rechecks its inputs before loading weights. Inference uses offline Hugging Face settings, disables reference synthesis and forces PyTorch weights-only loading. Leave the generated `.local/` directory and `.venv/` out of Git. For an alternate working directory, set `PRON_BENCH_DIR` consistently before setup and testing.

- `python benchmark.py` writes `.local/report.json` with fixture hashes, versions, individual timings, peak memory, internal estimates, flags, recognized text and phone alignments. `python summary.py` prints the comparison again.
- `python benchmark.py --only praat --repeats 5` writes `.local/praat.json` without replacing the full report. Other choices are `whisper-ctc`, `open-reference` and `open-free`.
- Reuse the same WAV files for performance comparisons. Running `python fixtures.py` again can change the generated waveform even with identical voice settings. Never substitute student recordings. The local report includes transcript text.

## Controls

The reference is “I usually wear blue jeans because they are comfortable.” Each voice produces five 16 kHz mono WAVs. The substitution uses “beans” in place of “jeans”. This tests a known mismatch. It does not simulate an actual learner error. The pause variant adds exactly 1.2 seconds between the two fragments. The noise variant adds seeded white noise at a signal-to-noise ratio of 10 dB. The harness rejects digital silence before model inference.

| Analyzer | Input and interpretation |
| --- | --- |
| [Praat via Parselmouth](https://parselmouth.readthedocs.io/en/stable/) | Voiced median pitch and [internal silence intervals](https://praat.org/manual/Sound__To_TextGrid__silences____.html). A relative threshold of −25 dB and 250 ms minimum pause can miss quiet gaps in noise. |
| [Whisper Phoneme CTC](https://huggingface.co/vb223/whisper-base-en-phoneme-ctc) | The MIT-licensed encoder and phone head align a fixed American English reading to 20 ms frames. The margin is the mean log probability of the expected sound minus that of the strongest nonblank alternative. We use a zero vowel suffix for the model vocabulary and make no stress judgments. The experiment omits the pickled regression model and reports raw evidence only. |
| [OpenPronounce](https://pypi.org/project/openpronounce/1.1.0/) with reference | The [English phone model](https://huggingface.co/OpenPronounce/wav2vec2-base-phones-en) and bundled scorer compare the expected sentence with the audio. The adapter disables word transcription, reference TTS and extra pitch contours in this mode. |
| OpenPronounce without reference | The same phone model plus [Wav2Vec2 Large 960h](https://huggingface.co/facebook/wav2vec2-large-960h) recognize the recording without the script. The adapter discards scores marked unreliable. The checkpoint reports a newly initialized masking embedding during loading. Evaluation runs without training-time masking. |

Run each analyzer in a separate CPU process. Warm up on the first clean clip. Time three calls per speech clip, excluding file reads and model initialization. Report the median of the eight per-clip medians. Peak resident memory includes imports and model loading. Total worker wall time includes startup, checksum verification and all repetitions. CPU inference uses two Torch threads. These timings describe the local machine only.

## Results from 27 December 2026

**Decision for this pilot.** Prioritize teacher-controlled replay around long pauses. Keep phone-level comparisons experimental and require a checked transcript. We have insufficient evidence to recommend hosting or learner-facing scores.

On an Apple M4 Pro with macOS 26.5, Python 3.12.8 and Praat 6.1.38, the eight speech clips ran from 3.3 to 4.9 seconds. Each mode completed 24 timed calls per run. Both silence files were rejected by the harness in every mode. Two runs on the same files returned identical analysis outputs for all 40 mode and clip combinations. Timing and memory varied as shown below.

| Analyzer | Median warm time per clip, runs 1 / 2 | Peak process memory, runs 1 / 2 |
| --- | ---: | ---: |
| Praat | 2.9 / 3.1 ms | 161 / 158 MiB |
| Whisper Phoneme CTC | 190.7 / 191.9 ms | 547 / 545 MiB |
| OpenPronounce with reference | 160.9 / 160.1 ms | 1,322 / 1,262 MiB |
| OpenPronounce without reference | 362.8 / 373.4 ms | 2,426 / 2,338 MiB |

### Did the controls behave as expected?

- **Timing.** For Samantha, Praat measured 0.29 seconds between fragments on the clean clip and 1.49 seconds on the paused clip, matching the added 1.20 seconds. For Daniel, the clean gap fell below the detection threshold and the paused clip measured 1.40 seconds. Praat reported no qualifying internal gap in either noisy clip. The noise test used the short gap only.
- **Known word change.** At the start of “jeans” the Whisper margin for /dʒ/ fell from +2.82 to −10.71 for Samantha and +5.06 to −10.96 for Daniel when the audio said “beans”. Yet 6 of 36 expected sounds for Samantha and 8 of 36 for Daniel had negative margins even on the clean clips. A negative margin alone is weak evidence of an error. The fixed US reading also cannot represent every valid accent.
- **Reference sensitivity.** OpenPronounce with the script flagged neither substitution as a mispronounced word. Without a script it transcribed “jeans” as “geens” and “jens” on the two clean clips. It did not flag either as unclear. A different recognized word can change the basis of the feedback.

Both voices read the same short sentence. Hiding the reference tests one processing mode. It cannot establish accuracy on unscripted IELTS answers. The observed margins and internal scores have no IELTS band mapping. There were no human ratings.

### What moves forward

[PR #54](https://github.com/nglphucvinh/english-teaching-platform/pull/54) completed the synthetic comparison. [Step 23B.1b](PILOT.md) tests pause timing in a public Static Space with Praat WebAssembly. The local browser comparison uses the original synthetic WAVs. Only generated tones appear in the demo. Docker remains a fallback. Keep OpenPronounce and Whisper Phoneme CTC local.

Before considering a wider pilot, review the [OpenPronounce license and privacy settings](https://openpronounce.github.io/), including its AGPL terms and disabled external speech synthesis. Check hosting eligibility, private access, costs, queue delays and failure behavior. A local warm runtime does not predict shared GPU performance. Keep permission for any additional service separate from Groq and OpenAI.

Use a separate, authorized evaluation set for tutor review. Include longer answers, unfamiliar vocabulary, legitimate accent variations, background noise and interviewer speech. Compare replay suggestions with teacher judgments, record missed issues and time spent dismissing misleading prompts, and withhold uncertain output. Follow the [remaining checks](../../checklist.md#step-23b1b--public-static-space-pilot).
