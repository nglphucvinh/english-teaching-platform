#!/usr/bin/env bash
# Check the actual backend before Compose can replace a running stack.
set -euo pipefail
binary=${1:?path to Linux backend}
case "$(uname -s)/$(uname -m)" in
    Linux/aarch64|Linux/arm64) host=arm64 ;;
    Linux/x86_64) host=amd64 ;;
    *) echo "Expected a Linux ARM64 or x86-64 host." >&2; exit 1 ;;
esac
target=${2:-$host}
if [[ "$target" != "$host" ]]; then
    echo "Requested $target but this runner is $host. Use a native runner." >&2
    exit 1
fi

# ELF64 little-endian identification and e_machine (bytes 18-19).
# od is part of coreutils and works on minimal hosts without binutils.
header=$(od -An -tx1 -N20 "$binary" | tr -d '[:space:]')
case "${header:0:12}-${header:36:4}" in
    7f454c460201-b700) arch=arm64 ;;
    7f454c460201-3e00) arch=amd64 ;;
    *) echo "Expected a 64-bit ARM or x86 Linux executable." >&2; exit 1 ;;
esac
if [[ "$arch" != "$host" ]]; then
    echo "Cannot deploy the $arch backend on this $host host." >&2
    exit 1
fi
echo "Verified Linux $arch backend."
