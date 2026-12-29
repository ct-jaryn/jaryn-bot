#!/bin/sh
set -eu
cd "$(dirname "$0")/.."

# 优先复用本机离线 Rust 工具链（如 RSI-3.0 同盘缓存），否则回退系统默认 cargo
if [ -z "${RUSTUP_HOME:-}" ] && [ -d "/Volumes/jarynHD/RSI-3.0/.rustup" ]; then
  export RUSTUP_HOME="/Volumes/jarynHD/RSI-3.0/.rustup"
fi
if [ -z "${CARGO_HOME:-}" ] && [ -d "/Volumes/jarynHD/RSI-3.0/.cargo" ]; then
  export CARGO_HOME="/Volumes/jarynHD/RSI-3.0/.cargo"
fi
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}"

if [ "${BZ_EMP_SKIP_ARCH_GATE:-0}" != "1" ] && [ -f "scripts/check-arch.py" ]; then
  python3 scripts/check-arch.py
fi

if [ $# -eq 0 ]; then
  set -- build --release --offline -p bot-app
fi

exec cargo "$@"
