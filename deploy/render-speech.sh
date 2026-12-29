#!/usr/bin/env bash
# Render native Rust service. All paths are resolved again at runtime.
set -euo pipefail
cd "$(dirname "$0")/.."
export SPEECH_PYTHON="$PWD/.render-speech/bin/python"
SPEECH_FFMPEG="$(command -v ffmpeg || true)"
export SPEECH_FFMPEG

check_runtime() {
    if [[ ! -x "$SPEECH_PYTHON" ]]; then
        echo "Speech runtime Python executable is missing or not executable." >&2
        return 1
    fi
    # Match the isolated environment used by Axum. Never read a resource key.
    # Two FFmpeg probes, up to 2 x 15s each, plus 10s for Python and the SDK.
    local status
    env -i timeout --kill-after=2s 70s "$SPEECH_PYTHON" -I deploy/check-speech.py "$SPEECH_FFMPEG" || {
        status=$?
        case "$status" in
            124) echo "Speech runtime check timed out after 70s." >&2 ;;
            137) echo "Speech runtime check was killed." >&2 ;;
        esac
        return "$status"
    }
}

case "${1:-}" in
    install)
        # Debian supplies pip separately from the system interpreter.
        /usr/bin/python3 -I -m venv --without-pip .render-speech
        /usr/bin/python3 -I -m pip --disable-pip-version-check --python "$SPEECH_PYTHON" install \
            --only-binary=:all: --require-hashes -r deploy/render-speech-requirements.txt
        check_runtime
        ;;
    check)
        check_runtime
        ;;
    start)
        if ! check_runtime; then
            echo "Speech runtime unavailable. Disabling Azure pronunciation for this process." >&2
            export AZURE_PRONUNCIATION_ENABLED=false
        fi
        exec ./target/release/english-platform-backend
        ;;
    *)
        echo "Usage: bash deploy/render-speech.sh install|check|start" >&2
        exit 2
        ;;
esac
