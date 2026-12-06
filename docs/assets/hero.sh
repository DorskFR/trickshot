#!/bin/sh
# Usage: hero.sh <server-url> <api-key>
set -eu
curl -fsS -H "X-API-Key: $2" -o "$(dirname "$0")/hero.png" \
  "$1/shot?url=https://www.rust-lang.org/&w=1280&h=800"
