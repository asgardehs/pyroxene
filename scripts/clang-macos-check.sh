#!/bin/sh
# Stands in for the C compiler when clippy checks the macOS code from Linux (scripts/check.sh).
#
# Some of the C (aws-lc-sys, for HTTPS) needs Apple's headers, which only come with Xcode. clang would
# take Linux's instead, and fail. Clippy only reads the Rust code and never links the C, so each file
# is compiled as if it were empty. Never build a program with this.
out=
compiles=
previous=
for argument in "$@"; do
    [ "$previous" = "-o" ] && out=$argument
    [ "$argument" = "-c" ] && compiles=yes
    previous=$argument
done
# cc-rs also asks the compiler what it is, and that needs the real answer
if [ -n "$compiles" ] && [ -n "$out" ]; then
    exec clang --target=arm64-apple-macosx -x c -c /dev/null -o "$out"
fi
exec clang "$@"
