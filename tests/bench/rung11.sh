#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

src="${1:?usage: $0 jdk-src-dir [module...]}"
shift
java_home="${JAVA_HOME:?set JAVA_HOME to the matching JDK}"
here="$(cd "$(dirname "$0")" && pwd)"
merapi="${MERAPI_BIN:-$here/../../target/release/merapi}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

if (($# == 0)); then
  set -- java.net.http java.xml java.desktop java.base
fi

for module in "$@"; do
  echo "$module"
  dir="$src/$module"
  test -f "$dir/module-info.java"
  find "$dir" -name '*.java' ! -name module-info.java ! -path '*/snippet-files/*' |
    sort | sed 's/.*/"&"/' > "$work/sources"
  test -s "$work/sources"
  args=(-nowarn -Xmaxerrs 1000000 -proc:none --patch-module "$module=$dir" "@$work/sources")
  reference="$work/javac/$module"
  candidate="$work/merapi/$module"
  mkdir -p "$reference" "$candidate"
  "$java_home/bin/javac" -d "$reference" "${args[@]}"
  "$merapi" -d "$candidate" "${args[@]}"
  test -s "$reference/module-info.class"
  python3 "$here/compare-classes.py" --javap "$java_home/bin/javap" "$reference" "$candidate"
done
