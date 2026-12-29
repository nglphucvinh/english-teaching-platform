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

# Reproduce the Render cold start. Stall the first version check only, then
# delegate to real FFmpeg. The wrapper must leave automatic Azure selection on.
mkdir bin
cat > bin/ffmpeg <<'FFMPEG'
#!/bin/bash
set -eu
if [[ "$1" == -version && ! -f first-attempt ]]; then
    touch first-attempt
    exec sleep 30
fi
if [[ "$1" != -version && -f stall-decode ]]; then
    exec sleep 30
fi
exec /usr/bin/ffmpeg "$@"
FFMPEG
chmod +x bin/ffmpeg
export PATH="$PWD/bin:$PATH"
EXPECTED=unset bash deploy/render-speech.sh start >recovery.log 2>&1 || { cat recovery.log; exit 1; }
cat recovery.log
grep -qF 'FFmpeg version check timed out after 15s (attempt 1/2). Retrying once.' recovery.log
grep -qF 'Speech runtime OK' recovery.log

# Repeated decode timeouts must still start the API with Groq and no Azure.
touch stall-decode
EXPECTED=false bash deploy/render-speech.sh start >timeout.log 2>&1 || { cat timeout.log; exit 1; }
grep -qF 'FFmpeg clip decode timed out after 15s (attempt 2/2)' timeout.log
grep -qF 'Disabling Azure pronunciation for this process' timeout.log
echo "Repeated FFmpeg timeouts: fallback verified."

# A broken executable must fail the install-time check without retrying.
printf '#!/bin/bash\nexit 42\n' > bin/ffmpeg
if bash deploy/render-speech.sh check >broken.log 2>&1; then
    echo "Broken FFmpeg passed verification" >&2
    exit 1
fi
grep -qF 'FFmpeg version check failed with exit code 42' broken.log
if grep -qF 'Retrying' broken.log; then exit 1; fi
EXPECTED=false bash deploy/render-speech.sh start >broken-start.log 2>&1
grep -qF 'FFmpeg version check failed with exit code 42' broken-start.log
mv .render-speech missing-runtime
EXPECTED=false bash deploy/render-speech.sh start >missing.log 2>&1
grep -qF 'Speech runtime Python executable is missing' missing.log
echo "Broken FFmpeg and missing Python: fallback verified."
TEST
