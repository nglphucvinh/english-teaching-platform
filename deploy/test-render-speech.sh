#!/usr/bin/env bash
# Reproduce Render's documented Debian 12 dependencies without mounting any secrets.
set -euo pipefail
cd "$(dirname "$0")/.."
image=$(docker build --platform linux/amd64 --quiet - <<'DOCKER'
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates python3-dev python3-pip python3-setuptools ffmpeg && rm -rf /var/lib/apt/lists/*
WORKDIR /opt/render/project/src
DOCKER
)
docker run --rm --platform linux/amd64 --user 10001:10001 -e HOME=/tmp -w /tmp \
    -v "$PWD/deploy/render-speech.sh:/tmp/deploy/render-speech.sh:ro" \
    -v "$PWD/deploy/render-speech-requirements.txt:/tmp/deploy/render-speech-requirements.txt:ro" \
    -v "$PWD/deploy/check-speech.py:/tmp/deploy/check-speech.py:ro" \
    -v "$PWD/backend/src/azure_speech.py:/tmp/backend/src/azure_speech.py:ro" \
    -i "$image" bash -eu <<'TEST'
bash deploy/render-speech.sh install
# Test the start wrapper with a stub in place of the API. No database or cloud access.
mkdir -p target/release
cat > target/release/english-platform-backend <<'STUB'
#!/bin/bash
set -eu
test "${AZURE_PRONUNCIATION_ENABLED-unset}" = "$EXPECTED"
test "$SPEAKING_PROVIDER" = groq
if [[ "$EXPECTED" == unset ]]; then
    test -x "$SPEECH_PYTHON"
    test -x "$SPEECH_FFMPEG"
fi
STUB
chmod +x target/release/english-platform-backend
export SPEAKING_PROVIDER=groq
EXPECTED=unset bash deploy/render-speech.sh start
AZURE_PRONUNCIATION_ENABLED=false EXPECTED=false bash deploy/render-speech.sh start
mv .render-speech missing-runtime
EXPECTED=false bash deploy/render-speech.sh start
TEST
