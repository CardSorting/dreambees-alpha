#!/usr/bin/env bash
# [LAYER: UI]
# Verification script for HEAV3NS-PRESS: checks formatting, clippy, test suite, and joy-check.

set -euo pipefail

echo "======================================================================"
echo "  RUNNING HEAV3NS-PRESS FULL REPOSITORY VERIFICATION"
echo "======================================================================"

echo "--> Checking Rust code formatting (cargo fmt --check)..."
cargo fmt --check

echo "--> Checking Clippy linter warnings (cargo clippy)..."
cargo clippy --all-targets -- -D warnings

echo "--> Running all tests (cargo test)..."
cargo test --all-targets

if [ -f "/Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs" ]; then
    echo "--> Running HEAV3NS-JOY sovereign architecture validator..."
    node /Users/bozoegg/Desktop/HEAV3NS-JOY/bin/joy-check.mjs .
fi

echo "--> Running documentation guardrails check..."
node scripts/docs-check.mjs .

echo "======================================================================"
echo "  ALL CHECKS PASSED: SOVEREIGN 100% CONFORMANCE"
echo "======================================================================"
