#!/usr/bin/env bash
# 本地/发布前统一校验：后端 fmt/check/单测 + 前端 typecheck/lint/build/测试。
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

cargo fmt --all -- --check
cargo check --workspace
cargo test -p mf-store -p mf-obs --lib
cargo test -p mf-admin --lib

cd frontend
if [ ! -d node_modules ]; then
  npm ci
fi
npm run typecheck
npm run lint
npm run build:admin
npm run build:portal
npm run test:admin -- --run
npm run test:portal -- --run
