#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
for script in *.sh; do bash -n "$script"; done
export DOMAIN=platform.example.com POSTGRES_PASSWORD=example JWT_SECRET=example
export MATERIALS_BUCKET=lesson-test AWS_ENDPOINT=https://example.r2.cloudflarestorage.com
export AWS_ACCESS_KEY_ID=example AWS_SECRET_ACCESS_KEY=example
docker compose config --quiet
docker run --rm -i -e DOMAIN caddy:2-alpine caddy validate --config - --adapter caddyfile < Caddyfile
