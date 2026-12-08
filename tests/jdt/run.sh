#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
jdk="${JDT_JDK:-/usr/lib/jvm/java-25-openjdk-amd64}"
out="${JDT_BUILD:-$root/target/jdt}"
merapi="${MERAPI:-$root/target/debug/merapi}"
compliance="${COMPLIANCE:-21}"
results="$(realpath -m "${RESULTS:-$out/results}")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

if [ ! -f "$out/classpath.txt" ]; then
    "$here/build.sh"
fi

props=(
    "-Dmerapi.results=$results"
    "-Dmerapi.jdt.annotation=$out/org.eclipse.jdt.annotation.jar"
    "-Dmerapi.jdt.annotation.v1=$out/lib/org.eclipse.jdt.annotation_1.2.100.v20241001-0914.jar"
    "-Dmerapi.jdt.tests=$out"
    "-Dcompliance=$compliance"
    "-Djdt.test.output_directory=$work"
)
equinox="$(tr ':' '\n' < "$out/classpath.txt" | grep '/org\.eclipse\.equinox\.common/' | head -1 || true)"
if [ -n "$equinox" ]; then
    props+=("-Dmerapi.equinox.common=$equinox")
fi
if [ "${ECJ:-0}" = "0" ]; then
    props+=("-Dmerapi.binary=$merapi")
fi
if [ -n "${FILTER:-}" ]; then
    props+=("-Dmerapi.filter=$FILTER")
fi

cd "$out"
"$jdk/bin/java" -Xmx2g "${props[@]}" -cp "$(cat "$out/classpath.txt")" \
    org.eclipse.jdt.core.tests.compiler.regression.MerapiJdtRunner "$@"
