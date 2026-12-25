#!/bin/sh
# Runs the checks from CLAUDE.md that Linux can do, before a commit: strict clippy for Linux,
# macOS and Windows, and the tests on Linux. CI still runs the tests on Windows and macOS.
#
#   scripts/check.sh
#
# It prints one line per check, and the end of the output of any that failed. The full output is in
# target/check/. A check whose tools aren't installed counts as failed, so nothing is skipped quietly.
set -u

cd "$(dirname "$0")/.."
LOGS=target/check
mkdir -p "$LOGS"
rm -f "$LOGS"/*.log "$LOGS"/*.failed

# The two halves run side by side, so each gets half the processors.
CARGO_BUILD_JOBS=$(( ($(nproc) + 1) / 2 ))
export CARGO_BUILD_JOBS

# check <name> <command...>
check() {
    name=$1
    shift
    began=$(date +%s)
    if "$@" >"$LOGS/$name.log" 2>&1; then
        echo "ok      $name ($(($(date +%s) - began)) s)"
    else
        : >"$LOGS/$name.failed"
        echo "FAILED  $name ($(($(date +%s) - began)) s)"
    fi
}

# need <name> <what to install> <program...>: false, and counted as failed, if a program is missing
need() {
    name=$1
    install=$2
    shift 2
    for program in "$@"; do
        if ! command -v "$program" >/dev/null 2>&1; then
            echo "$program isn't installed. $install" >"$LOGS/$name.log"
            : >"$LOGS/$name.failed"
            echo "FAILED  $name (not run)"
            return 1
        fi
    done
}

linux() {
    check clippy-linux cargo clippy --all-targets -- -D warnings
    # Without these two, the tests that use them skip themselves.
    need tests "The tests need Git and Typst (cargo install typst-cli)." git typst &&
        check tests cargo test
}

# These have their own target folder, so they don't wait for the Linux half or disturb its build.
others() {
    export CARGO_TARGET_DIR=target/cross
    need clippy-macos "On Fedora: sudo dnf install clang llvm" clang llvm-ar &&
        check clippy-macos env CC_aarch64_apple_darwin="$PWD/scripts/clang-macos-check.sh" AR_aarch64_apple_darwin=llvm-ar \
            cargo clippy --target aarch64-apple-darwin --all-targets -- -D warnings
    need clippy-windows "On Fedora: sudo dnf install mingw64-gcc" x86_64-w64-mingw32-gcc &&
        check clippy-windows cargo clippy --target x86_64-pc-windows-gnu --all-targets -- -D warnings
}

# Ctrl+C doesn't reach programs a script runs in the background, so stop them here.
stop() {
    trap - INT TERM
    for half in $linux $others; do
        # shellcheck disable=SC2046 # one process id per word
        kill "$half" $(pgrep -P "$half") 2>/dev/null
    done
    echo "Stopped."
    exit 130
}

linux &
linux=$!
others &
others=$!
trap stop INT TERM
wait "$linux" "$others"

failed=0
for mark in "$LOGS"/*.failed; do
    [ -e "$mark" ] || continue
    failed=1
    log="${mark%.failed}.log"
    echo
    echo "--- $log"
    tail -n 60 "$log"
done
[ "$failed" = 0 ] && echo "All checks passed."
exit "$failed"
