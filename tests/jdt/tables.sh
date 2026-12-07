#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
jdk="${JDT_JDK:-/usr/lib/jvm/java-25-openjdk-amd64}"
out="${JDT_BUILD:-$root/target/jdt}"

if [ ! -f "$out/classpath.txt" ]; then
    "$here/build.sh"
fi
{
    echo "use super::Problem;"
    echo
    "$jdk/bin/java" -cp "$(cat "$out/classpath.txt")" org.eclipse.jdt.core.tests.compiler.regression.MerapiTables
} > "$root/crates/merapi-driver/src/ecj/tables.rs"
