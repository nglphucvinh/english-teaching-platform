---
title: Pause Lab
emoji: 🎧
colorFrom: green
colorTo: blue
sdk: static
app_file: dist/index.html
---

# Pause Lab

Explore how Praat detects a quiet interval between two synthetic tones. Switch
between the long gap, short gap and silence controls. Use low playback volume.

Audio is generated and measured in your browser. This demonstration has no
microphone access, upload field, audio API, external analytics or scoring.
The host still serves the page and its assets. A quiet interval alone cannot
establish a pronunciation error or an IELTS band.

## Build

This Space serves prebuilt files directly. To reproduce the build locally,
use Node.js 20 or newer. Run `npm ci --ignore-scripts --omit=dev && npm run build`
and serve `dist/` over HTTP. The build copies the pinned
[praat-wasm 6.4.6200](https://www.npmjs.com/package/praat-wasm/v/6.4.6200)
runtime and its JavaScript bindings without modification. Praat WebAssembly
is distributed under [GPL v3 or later](https://www.gnu.org/licenses/gpl-3.0.html).
See the [upstream source and build instructions](https://github.com/reynoldsnlp/praat.github.io/tree/f2da7c33e1ae99cb134251cbd90b5e5fecf2e4cc).
