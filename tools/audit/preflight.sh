#!/usr/bin/env bash
# Calcule une fois les faits communs à une campagne d'audit (skill audit-campaign), pour que les agents les lisent au
# lieu de recompiler chacun de son côté. Sorties dans target/audit/ ; SUMMARY.txt donne le verdict par contrôle.
set -uo pipefail
cd "$(dirname "$0")/../.."
out=target/audit
mkdir -p "$out"

{
  echo "commit $(git rev-parse --short HEAD) $(git status --porcelain | grep -q . && echo '(modifications non validées)')"
  rustc --version
} >"$out/SUMMARY.txt"

run() {
  name=$1
  shift
  if "$@" >"$out/$name.log" 2>&1; then verdict=OK; else verdict=ERROR; fi
  echo "$verdict $name : $* (détail : $out/$name.log)" | tee -a "$out/SUMMARY.txt"
}

run fmt cargo fmt --all --check
run clippy cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
run tests cargo nextest run --workspace --all-features --locked --no-fail-fast
run doctests cargo test --workspace --doc --all-features --locked
run deny cargo deny check
run duplicates cargo tree -d --workspace --all-features --locked
run tree cargo tree --workspace --all-features --locked --depth 1
