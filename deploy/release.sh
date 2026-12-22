#!/usr/bin/env bash
# Run from an extracted release on the Linux host. No secrets in the archive.
set -euo pipefail
cd "$(dirname "$0")"
bash verify-arch.sh api/english-platform-backend
root="$HOME/platform"
env_file="$root/production.env"
test -s "$env_file"
test "$(stat -c %a "$env_file")" = 600
domain=$(sed -n 's/^DOMAIN=//p' "$env_file")
[[ "$domain" =~ ^[a-z0-9.-]+$ ]]
grep -Eq '^POSTGRES_PASSWORD=[a-fA-F0-9]{64}$' "$env_file"
grep -Eq '^AWS_ENDPOINT=https://[a-z0-9.-]+\.r2\.cloudflarestorage\.com$' "$env_file"
test -s api/english-platform-backend
test -s dist/index.html
exec 9>"$root/deploy.lock"
flock -n 9
compose=(docker compose --env-file "$env_file")
"${compose[@]}" config --quiet
"${compose[@]}" up -d --build --wait --wait-timeout 180
curl --fail --silent --show-error --max-time 10 --retry 8 --retry-all-errors \
    --retry-max-time 120 "https://$domain/api/health" | grep -q '"database":"ok"'
curl --fail --silent --show-error --max-time 15 "https://$domain/" | cmp - dist/index.html
ln -sfnT "$PWD" "$root/current"
