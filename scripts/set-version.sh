#!/usr/bin/env bash
set -euo pipefail
usage() {
  echo "usage: $0 <version> | $0 --check [<version or tag>]" >&2
  exit 2
}
cd "$(dirname "$0")/.."
current=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
files=(crates/*/Cargo.toml)
if [ "${1:-}" = --check ]; then
  [ $# -le 2 ] || usage
  expected="${2:-$current}"
  expected="${expected#v}"
  failed=0
  verify() {
    if [ "$2" != "$expected" ]; then
      echo "$1: found '$2', expected '$expected'" >&2
      failed=1
    fi
  }
  verify Cargo.toml "$current"
  for file in "${files[@]}"; do
    while read -r found; do
      verify "$file" "$found"
    done < <(sed -n 's/^merapi-[a-z]* = { version = "\([^"]*\)".*/\1/p' "$file")
  done
  while read -r name found; do
    verify "Cargo.lock ($name)" "$found"
  done < <(awk -F'"' '/^name = "merapi-/ { name = $2 } /^version = / && name { print name, $2; name = "" }' Cargo.lock)
  verify java/merapi-maven/pom.xml "$(sed -n 's/^  <version>\(.*\)<\/version>$/\1/p' java/merapi-maven/pom.xml)"
  verify tests/maven/pom.xml "$(sed -n 's/.*<merapi.version>\(.*\)<\/merapi.version>.*/\1/p' tests/maven/pom.xml)"
  [[ "$expected" == *-dev ]] || verify README.md "$(sed -n '/<artifactId>merapi-maven<\/artifactId>/{n;s/.*<version>\(.*\)<\/version>.*/\1/p;}' README.md)"
  [ "$failed" = 0 ] && echo "every file has version $expected"
  exit "$failed"
fi
[ $# -eq 1 ] || usage
version="${1#v}"
number='(0|[1-9][0-9]*)'
label='(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)'
[[ "$version" =~ ^$number\.$number\.$number(-$label(\.$label)*)?$ ]] || usage
edit() {
  local file="$1"
  shift
  sed "$@" "$file" > "$file.new"
  cat "$file.new" > "$file"
  rm "$file.new"
}
edit Cargo.toml "/^\[workspace\.package\]/,/^\[/s/^version = \".*\"$/version = \"$version\"/"
for file in "${files[@]}"; do
  edit "$file" "s/^\(merapi-[a-z]* = { version = \)\"[^\"]*\"/\1\"$version\"/"
done
awk -v version="$version" '
  /^name = "merapi-/ { ours = 1 }
  /^version = / && ours { print "version = \"" version "\""; ours = 0; next }
  { print }
' Cargo.lock > Cargo.lock.new
cat Cargo.lock.new > Cargo.lock
rm Cargo.lock.new
edit java/merapi-maven/pom.xml "s/^  <version>.*<\/version>$/  <version>$version<\/version>/"
edit tests/maven/pom.xml "s/<merapi.version>.*<\/merapi.version>/<merapi.version>$version<\/merapi.version>/"
[[ "$version" == *-dev ]] || edit README.md "/<artifactId>merapi-maven<\/artifactId>/{n;s/<version>.*<\/version>/<version>$version<\/version>/;}"
"$0" --check "$version"
