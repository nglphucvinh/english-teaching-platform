#!/usr/bin/env bash
# Render native Rust service. All paths are resolved again at runtime.
set -euo pipefail
cd "$(dirname "$0")/.."
export SPEECH_PYTHON="$PWD/.render-speech/bin/python"
SPEECH_FFMPEG="$(command -v ffmpeg || true)"
export SPEECH_FFMPEG

check_runtime() {
    # Match the isolated environment used by Axum. Never read a resource key.
    env -i timeout 20 "$SPEECH_PYTHON" -I deploy/check-speech.py "$SPEECH_FFMPEG"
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
