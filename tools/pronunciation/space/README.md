---
title: Synthetic pause pilot
emoji: 🎧
colorFrom: blue
colorTo: green
sdk: docker
app_port: 7860
---

# Synthetic pause pilot

Use a dedicated **private** CPU Basic Space with a random 64-character hex
`PILOT_TOKEN` secret. Keep persistent storage disabled.

Only the three generated tone controls and ten pinned synthetic speech
fixtures are accepted. Never submit personal recordings. Authenticated
`POST /v1/pauses` accepts raw `audio/wav` with `X-Pilot-Token` and returns
internal quiet intervals in seconds or withholds output for silence.
`GET /health` reports readiness. No grades or teacher feedback are produced.
