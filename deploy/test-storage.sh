#!/usr/bin/env bash
# Disposable storage for an isolated sqlx test. Never use a live bucket here.
set -euo pipefail
container=$(docker run --rm --detach --publish 127.0.0.1::9000 \
    -e RUSTFS_ACCESS_KEY=localtest -e RUSTFS_SECRET_KEY=test-only-platform18 \
    rustfs/rustfs@sha256:2b7ab5b97481d4670de29826b09999ec809ad94e1825cec39642023477742620 /data)
trap 'docker stop "$container" >/dev/null' EXIT
endpoint=$(docker port "$container" 9000/tcp)
curl -fsS --max-time 10 --retry 8 --retry-all-errors --retry-max-time 90 \
    --aws-sigv4 aws:amz:us-east-1:s3 -u localtest:test-only-platform18 \
    -X PUT "http://$endpoint/lesson-test"
TEST_S3_PORT="${endpoint##*:}" cargo test --locked -p english-platform-backend -- --ignored direct_deck_roundtrip speaking_storage_roundtrip
