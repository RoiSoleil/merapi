#!/usr/bin/env bash
set -euo pipefail
[ $# -eq 1 ] || { echo "usage: $0 <notes>" >&2; exit 2; }
[ -f "$1" ] || { echo "$1 is missing" >&2; exit 1; }
failed=0
refuse() {
  if found=$(grep -nE "$2" "$1"); then
    printf '%s: %s\n%s\n' "$1" "$3" "$found" >&2
    failed=1
  fi
}
refuse "$1" 'TO FILL' 'not complete'
refuse "$1" '^# .*\(draft\)|^> Draft' 'still a draft'
if found=$(grep -noE '\]\([^)]*\)|^ *\[[^]]+\]: *[^ ]+' "$1" | grep -vE '\]\(https?://|\]: *https?://'); then
  printf '%s: relative links\n%s\n' "$1" "$found" >&2
  failed=1
fi
exit "$failed"
