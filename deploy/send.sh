#!/usr/bin/env bash
# Called only by the protected production job with a release from the same run.
set -euo pipefail
umask 077
[[ "$DEPLOY_HOST" =~ ^[a-zA-Z0-9][a-zA-Z0-9.-]*$ ]]
[[ "$DEPLOY_USER" =~ ^[a-z_][a-z0-9_-]*$ ]]
[[ "$GITHUB_SHA" =~ ^[0-9a-f]{40}$ ]]
key_dir=$(mktemp -d)
trap 'rm -f "$key_dir/key" "$key_dir/known_hosts"; rmdir "$key_dir"' EXIT
printf '%s\n' "$DEPLOY_KEY" > "$key_dir/key"
printf '%s\n' "$DEPLOY_KNOWN_HOSTS" > "$key_dir/known_hosts"
unset DEPLOY_KEY DEPLOY_KNOWN_HOSTS
ssh -i "$key_dir/key" -o BatchMode=yes -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes \
    -o UserKnownHostsFile="$key_dir/known_hosts" "$DEPLOY_USER@$DEPLOY_HOST" \
    "set -eu; umask 077; cd ~/platform/releases; dir=\$(mktemp -d $GITHUB_SHA.XXXXXXXX); cd \"\$dir\"; tar xzf -; bash release.sh" < release.tar.gz
