#!/usr/bin/env bash
set -uo pipefail
export LC_ALL=C.UTF-8

usage() {
    echo "usage: $0 <merapi binary> <test path>... " >&2
    echo "env: JDK (default: \$JAVA_HOME), JTREG (default: jtreg), OUT (default: a temporary directory)," >&2
    echo "     JOBS (default: 2), MERAPI_MEMORY_MAX (default: 2G)" >&2
    exit 2
}

[ $# -ge 2 ] || usage
MERAPI=$(realpath "$1")
shift
JDK=${JDK:-${JAVA_HOME:-}}
[ -n "$JDK" ] && [ -x "$JDK/bin/javac" ] || { echo "set JDK or JAVA_HOME" >&2; exit 2; }
JDK=$(realpath "$JDK")
JTREG=${JTREG:-jtreg}
JOBS=${JOBS:-2}
OUT=${OUT:-$(mktemp -d)}
mkdir -p "$OUT"
OUT=$(realpath "$OUT")

COMPILE_JDK="$OUT/merapi-jdk"
rm -rf "$COMPILE_JDK"
mkdir -p "$COMPILE_JDK/bin"
for entry in "$JDK"/*; do
    [ "$(basename "$entry")" = bin ] || ln -s "$entry" "$COMPILE_JDK/$(basename "$entry")"
done
for tool in "$JDK"/bin/*; do
    [ "$(basename "$tool")" = javac ] || ln -s "$tool" "$COMPILE_JDK/bin/$(basename "$tool")"
done
{
    echo '#!/usr/bin/env bash'
    printf 'export JAVA_HOME=%q\n' "$JDK"
    printf 'log=%q\n' "$OUT/invocations.txt"
    cat <<'EOF'
for arg in "$@"; do
    case "$arg" in
        -J-Dtest.name=*) printf '%s\n' "${arg#*=}" >> "$log"; break ;;
    esac
done
EOF
    printf 'exec systemd-run --user --scope -q -p MemoryMax=%q -p MemorySwapMax=0 timeout 120 %q --mode=javac "$@"\n' \
        "${MERAPI_MEMORY_MAX:-2G}" "$MERAPI"
} > "$COMPILE_JDK/bin/javac"
: > "$OUT/invocations.txt"
chmod +x "$COMPILE_JDK/bin/javac"

run() {
    name=$1
    shift
    rm -rf "$OUT/$name"
    "$JTREG" -jdk:"$JDK" "$@" -othervm -conc:"$JOBS" -timeoutFactor:4 \
        -w:"$OUT/$name/work" -r:"$OUT/$name/report" -v:summary "${TESTS[@]}" > "$OUT/$name.txt" 2>&1
    status=$?
    awk '/^(Passed|FAILED|Error): / && !/^Error: Some tests failed or other problems occurred\.$/ { sub(/:$/, "", $1); print $1, $2 }' "$OUT/$name.txt" | sort -k2 > "$OUT/$name.res"
    if [ ! -s "$OUT/$name.res" ] || ! grep -q 'Results written to' "$OUT/$name.txt"; then
        echo "jtreg did not finish with $name (exit $status), see $OUT/$name.txt" >&2
        exit 1
    fi
}

TESTS=("$@")
run javac
run merapi -compilejdk:"$COMPILE_JDK"

join -1 2 -2 2 -a 1 -a 2 -e MISSING -o 0,1.1,2.1 "$OUT/javac.res" "$OUT/merapi.res" > "$OUT/results.txt"
same=$(awk '$2 == $3' "$OUT/results.txt" | wc -l)
total=$(wc -l < "$OUT/results.txt")
echo "same outcome as javac: $same/$total"
awk '$2 != $3 { print $2 " with javac, " $3 " with merapi: " $1 }' "$OUT/results.txt"
echo "results: $OUT/results.txt"
[ "$same" -eq "$total" ]
