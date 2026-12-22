#!/usr/bin/env bash
# Merges the latest L5P-Keyboard-RGB into rust/L5P-Keyboard-RGB. Needs a clean working tree.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
git subtree pull --prefix=rust/L5P-Keyboard-RGB https://github.com/4JX/L5P-Keyboard-RGB main --squash \
  -m "Update L5P-Keyboard-RGB"
