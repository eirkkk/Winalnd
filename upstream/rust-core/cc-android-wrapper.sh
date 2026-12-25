#!/bin/sh
# cc-rs appends an unversioned --target=aarch64-linux-android which Termux's
# libc headers reject ("Unversioned target triples are not supported"). Append
# a versioned target last so it wins, and keep API 30 for AHardwareBuffer.
exec /data/data/com.termux/files/usr/bin/clang "$@" --target=aarch64-linux-android30
