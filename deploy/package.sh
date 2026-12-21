#!/usr/bin/env bash
set -euo pipefail
stage=$(mktemp -d)
mkdir "$stage/api"
cp deploy/api/Dockerfile "$stage/api/"
cp "${1:?path to the compiled backend}" "$stage/api/english-platform-backend"
cp deploy/{compose.yaml,Caddyfile,release.sh,snapshot.sh} "$stage/"
cp -R frontend/dist "$stage/dist"
tar czf release.tar.gz -C "$stage" compose.yaml Caddyfile api release.sh snapshot.sh dist
