#!/bin/sh
# Builds the program on a Mac: "sh build.sh" for the Kindle, "sh build.sh mac" to test it here.
# Needs Apple's command line tools and Rust, with:
#   rustup target add arm-unknown-linux-musleabi
#   rustup component add llvm-tools
cd "$(dirname "$0")" || exit 1
PATH="$HOME/.cargo/bin:$PATH"
OUT="${CARGO_TARGET_DIR:-target}"
if [ "$1" = mac ]; then
    exec cargo build --release
fi
T=arm-unknown-linux-musleabi
export CC_arm_unknown_linux_musleabi=clang
# Apple's own ar cannot index Linux files.
AR_arm_unknown_linux_musleabi="$(ls "$(rustc --print sysroot)"/lib/rustlib/*/bin/llvm-ar)" || exit 1
export AR_arm_unknown_linux_musleabi
# -U__musl__: otherwise clang looks for Linux system files that a Mac does not have.
export CFLAGS_arm_unknown_linux_musleabi="-U__musl__ -march=armv7-a -mfloat-abi=soft"
export CARGO_TARGET_ARM_UNKNOWN_LINUX_MUSLEABI_LINKER=rust-lld
# Two builds: the plain one runs on any Kindle, the fast one uses the arithmetic unit of the
# Kindle 4 (Cortex-A8). display.sh takes the fast one if it passes a small test.
(CARGO_TARGET_DIR="$OUT/fast" RUSTFLAGS="-C target-cpu=cortex-a8" cargo build --release --target $T) &
fast=$!
cargo build --release --target $T && cp "$OUT/$T/release/kindle-screens" ../kindle/kindle-screens || exit 1
wait $fast && cp "$OUT/fast/$T/release/kindle-screens" ../kindle/kindle-screens-fast
