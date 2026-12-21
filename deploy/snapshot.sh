#!/usr/bin/env bash
# Offline snapshot or restore to a fresh installation. Use an encrypted mount.
set -euo pipefail
umask 077
cd "$(dirname "$0")"
env_file=${PLATFORM_ENV_FILE:-$HOME/platform/production.env}
dest=${2:?provide an absolute snapshot directory}
[[ "$dest" = /* && "$dest" != / ]]
bucket=$(sed -n 's/^MATERIALS_BUCKET=//p' "$env_file")
[[ "$bucket" =~ ^[a-z0-9][a-z0-9-]+$ ]]
export MATERIALS_BUCKET="$bucket"
compose=(docker compose --env-file "$env_file")
running=$("${compose[@]}" ps --services --status running)
if grep -q '^api$' <<<"$running"; then
    echo "Stop all API replicas during the snapshot or restore." >&2
    exit 1
fi
grep -q '^database$' <<<"$running"
database() { "${compose[@]}" exec -T database "$@"; }
objects() {
    "${compose[@]}" run --rm -T --no-deps --user "$(id -u):$(id -g)" \
        -v "$dest/objects:/backup" objects --config /dev/null "$@"
}
case "${1:-}" in
    backup)
        mkdir "$dest"
        mkdir "$dest/objects"
        database pg_dump -U platform -Fc platform > "$dest/database.dump"
        objects copy "store:$bucket" /backup
        objects check "store:$bucket" /backup --download
        (cd "$dest" && find database.dump objects -type f -exec shasum -a 256 {} + > SHA256SUMS.tmp && mv SHA256SUMS.tmp SHA256SUMS)
        ;;
    restore)
        (cd "$dest" && shasum -a 256 -c SHA256SUMS)
        tables=$(database psql -XAt -U platform -d platform -c "SELECT count(*) FROM pg_tables WHERE schemaname='public'")
        [[ "$tables" = 0 ]] || { echo "The destination database must be empty." >&2; exit 1; }
        existing=$(objects lsf "store:$bucket" --max-depth 1)
        [[ -z "$existing" ]] || { echo "The destination bucket must be empty." >&2; exit 1; }
        objects copy /backup "store:$bucket" --immutable
        objects check /backup "store:$bucket" --download
        database pg_restore -U platform -d platform --single-transaction --no-owner < "$dest/database.dump"
        ;;
    *) echo "Usage: snapshot.sh backup|restore /absolute/path" >&2; exit 1 ;;
esac
