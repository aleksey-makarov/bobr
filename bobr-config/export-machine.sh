#!/usr/bin/env bash
set -euo pipefail

directory=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
temporary=$(mktemp -- "${directory}/.machine.json.XXXXXX")
trap 'rm -f -- "$temporary"' EXIT

nickel export --format json --field config "${directory}/machine.ncl" > "$temporary"
mv -fT -- "$temporary" "${directory}/machine.json"
