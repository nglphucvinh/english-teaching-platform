#!/usr/bin/env bash
# Exercise the guard on native Linux, including a backend built for the other CPU.
set -euo pipefail
cd "$(dirname "$0")"
stage=$(mktemp -d)
trap 'rm -f "$stage/foreign"; rmdir "$stage"' EXIT
case "$(uname -m)" in
    aarch64|arm64) other=amd64; machine='\x3e\x00' ;;
    x86_64) other=arm64; machine='\xb7\x00' ;;
    *) exit 1 ;;
esac
bash verify-arch.sh /bin/true
cp /bin/true "$stage/foreign"
printf '%b' "$machine" | dd of="$stage/foreign" bs=1 seek=18 conv=notrunc status=none
if bash verify-arch.sh "$stage/foreign" || bash verify-arch.sh /bin/true "$other" || bash verify-arch.sh /dev/null; then
    echo "An incompatible deployment target was accepted." >&2
    exit 1
fi
