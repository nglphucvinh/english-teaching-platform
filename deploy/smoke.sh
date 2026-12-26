#!/usr/bin/env bash
# Run only on a fresh Linux CI runner. No production credentials or public DNS.
set -euo pipefail
stage=$(mktemp -d)
tar xzf release.tar.gz -C "$stage"
cd "$stage"
bash verify-arch.sh api/english-platform-backend
export WEB_HTTP_BIND=127.0.0.1: WEB_HTTPS_BIND=127.0.0.1:
export DOMAIN=localhost POSTGRES_PASSWORD=disposable
export JWT_SECRET=local-stack-test-only-never-use-in-production
export MATERIALS_BUCKET=lesson-test AWS_ENDPOINT=https://example.invalid
export AWS_ACCESS_KEY_ID=example AWS_SECRET_ACCESS_KEY=example OPENAI_API_KEY= GROQ_API_KEY= SPEAKING_PROVIDER=
export COMPOSE_PROJECT_NAME="platform-test-$GITHUB_RUN_ID"
trap 'docker compose down --volumes' EXIT
# The backup helper uses a separate Compose profile. Verify it starts here too.
docker compose run --rm -T --no-deps objects version
docker compose up --build -d --wait --wait-timeout 150
binding=$(docker compose port web 443)
[[ "$binding" = 127.0.0.1:* ]]
docker compose cp web:/data/caddy/pki/authorities/local/root.crt ./ca.pem
curl --connect-to "localhost:443:$binding" --cacert ca.pem --retry 5 --retry-all-errors -fsS https://localhost/api/health | grep -q '"database":"ok"'
curl --connect-to "localhost:443:$binding" --cacert ca.pem -fsS https://localhost/ | cmp - dist/index.html
