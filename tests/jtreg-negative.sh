#!/usr/bin/env bash
set -u

usage() {
    echo "usage: $0 <merapi binary> [langtools javac test dir] [jobs]" >&2
    echo "env: JDK (default: \$JAVA_HOME), OUT (default: a temporary directory)" >&2
    exit 2
}

[ $# -ge 1 ] || usage
MERAPI=$(realpath "$1")
TESTS=$(realpath "${2:-$HOME/git/jdk/test/langtools/tools/javac}")
JOBS=${3:-2}
JDK=${JDK:-${JAVA_HOME:-}}
[ -n "$JDK" ] && [ -x "$JDK/bin/javac" ] || { echo "set JDK or JAVA_HOME" >&2; exit 2; }
OUT=${OUT:-$(mktemp -d)}
mkdir -p "$OUT"

candidates() {
    grep -rlZ --include='*.java' -e '@compile/fail' "$TESTS" | while IFS= read -r -d '' f; do
        if grep -q -e '@library' -e '@build' -e '@ignore' -e '@enablePreview' -e '-processor' \
            -e '@compile/process' -e '@compile/fail/process' -e '@compile[^ ]* .*\${' "$f"; then
            continue
        fi
        printf '%s\n' "$f"
    done
}

compile_lines() {
    grep -o '@compile[^ ]* .*' "$1" | sed -e 's/[[:space:]]*\*\/.*$//' -e 's/[[:space:]]*$//'
}

run_lines() {
    tool=$1
    f=$2
    d=$3
    out=$4
    mkdir -p "$d/$out"
    src=$(dirname "$f")
    n=0
    compile_lines "$f" | while IFS= read -r line; do
        n=$((n + 1))
        tag=${line%% *}
        rest=${line#* }
        expect=pass
        case "$tag" in
            */fail*) expect=fail ;;
        esac
        read -r -a words <<< "$rest"
        if [ "$tool" = javac ]; then
            (cd "$src" && timeout 120 "$JDK/bin/javac" -d "$d/$out" -cp "$d/$out" "${words[@]}") > "$d/$out.$n.txt" 2>&1
        else
            (cd "$src" && JAVA_HOME="$JDK" systemd-run --user --scope -q -p MemoryMax=${MERAPI_MEMORY_MAX:-2G} -p MemorySwapMax=0 timeout 120 "$MERAPI" -d "$d/$out" -cp "$d/$out" "${words[@]}") > "$d/$out.$n.txt" 2>&1
        fi
        code=$?
        if [ "$tool" = merapi ] && { [ $code -eq 137 ] || [ $code -eq 9 ]; }; then
            echo "$n $expect memory"
        elif grep -q 'panicked' "$d/$out.$n.txt" || [ $code -gt 2 ]; then
            echo "$n $expect crash"
        elif [ $code -eq 0 ]; then
            echo "$n $expect pass"
        else
            echo "$n $expect fail"
        fi
    done
}

worker() {
    f=$1
    id=$(printf '%s' "$f" | md5sum | cut -c1-12)
    d="$OUT/work/$id"
    rm -rf "$d"
    mkdir -p "$d"
    run_lines javac "$f" "$d" j > "$d/javac.res"
    if [ ! -s "$d/javac.res" ] || awk '$2 != $3 { bad = 1 } END { exit !bad }' "$d/javac.res"; then
        echo "javacdiff $f"
        return
    fi
    run_lines merapi "$f" "$d" m > "$d/merapi.res"
    if grep -q ' memory$' "$d/merapi.res"; then
        echo "memory $f"
    elif grep -q ' crash$' "$d/merapi.res"; then
        echo "crash $f"
    elif awk '$2 == "fail" && $3 == "pass" { bad = 1 } END { exit !bad }' "$d/merapi.res"; then
        echo "accept $f"
    elif awk '$2 == "pass" && $3 == "fail" { bad = 1 } END { exit !bad }' "$d/merapi.res"; then
        echo "reject $f"
    else
        echo "pass $f"
    fi
}

export -f worker run_lines compile_lines
export MERAPI JDK OUT

candidates | xargs -P "$JOBS" -I{} bash -c 'worker "$1"' _ {} > "$OUT/results.txt"

for k in pass accept reject crash memory javacdiff; do
    printf '%-9s %s\n' "$k" "$(grep -c "^$k " "$OUT/results.txt")"
done
pass=$(grep -c '^pass ' "$OUT/results.txt")
fail=$(grep -c -e '^accept ' -e '^reject ' -e '^crash ' -e '^memory ' "$OUT/results.txt")
total=$((pass + fail))
[ $total -gt 0 ] && echo "negative acceptance pass rate: $pass/$total ($((100 * pass / total))%)"
echo "results: $OUT/results.txt"
