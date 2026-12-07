#!/usr/bin/env bash
# 本地与 CI 共用的检查：fmt + clippy + Rust 测试 + 发版工具测试。
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
python3 -m unittest tools/test_release.py
