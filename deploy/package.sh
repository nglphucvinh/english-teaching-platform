#!/usr/bin/env bash
set -euo pipefail
backend=${1:?path to the compiled backend}
bash deploy/verify-arch.sh "$backend" "${2:?target architecture}"
stage=$(mktemp -d)
mkdir "$stage/api"
cp deploy/api/Dockerfile "$stage/api/"
cp "$backend" "$stage/api/english-platform-backend"
cp deploy/{compose.yaml,Caddyfile,release.sh,snapshot.sh,verify-arch.sh} "$stage/"
cp -R frontend/dist "$stage/dist"
tar czf release.tar.gz -C "$stage" compose.yaml Caddyfile api release.sh snapshot.sh verify-arch.sh dist
