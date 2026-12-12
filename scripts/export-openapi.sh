#!/usr/bin/env bash
# Regenerates the public API document the website's API reference is built
# from. Run it after changing an operation an API token can call; a backend
# test fails while the committed file is out of date.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
output="$repo_root/website/openapi/indelible.json"

cd "$repo_root/backend"
cargo run --quiet -p ind-http-api --example export_openapi -- --public "$output"
echo "wrote ${output#"$repo_root"/}"
