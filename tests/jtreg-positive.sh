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
    grep -rlZ --include='*.java' -e '@test' "$TESTS" | while IFS= read -r -d '' f; do
        if grep -q -e '@library' -e '@modules' -e '@build' -e '@compile/fail' -e '@compile/ref' \
            -e '@enablePreview' -e '-XD' -e '--enable-preview' -e '@ignore' "$f"; then
            continue
        fi
        if grep -q -e '@compile' -e '@run main' "$f"; then
            printf '%s\n' "$f"
        fi
    done
}

worker() {
    f=$1
    id=$(printf '%s' "$f" | md5sum | cut -c1-12)
    d="$OUT/work/$id"
    rm -rf "$d"
    mkdir -p "$d/j" "$d/m"
    if ! "$JDK/bin/javac" -nowarn -d "$d/j" "$f" > "$d/javac.txt" 2>&1; then
        echo "negative $f"
        return
    fi
    JAVA_HOME="$JDK" systemd-run --user --scope -q -p MemoryMax=${MERAPI_MEMORY_MAX:-2G} -p MemorySwapMax=0 timeout 60 "$MERAPI" -nowarn -d "$d/m" "$f" > "$d/merapi.txt" 2>&1
    code=$?
    if [ $code -eq 137 ] || [ $code -eq 9 ]; then
        echo "memory $f"
        return
    fi
    if [ $code -ne 0 ]; then
        if grep -q 'panicked' "$d/merapi.txt" || [ $code -gt 2 ]; then
            echo "crash $f"
        elif grep -q 'is not implemented yet' "$d/merapi.txt"; then
            echo "later $f"
        else
            echo "reject $f"
        fi
        return
    fi
    run=$(grep -m1 -o '@run main.*' "$f")
    if [ -n "$run" ]; then
        read -r -a words <<< "${run#@run }"
        opts=()
        main=""
        args=()
        i=1
        while [ $i -lt ${#words[@]} ]; do
            w=${words[$i]}
            if [ -z "$main" ]; then
                case "$w" in
                    -cp|-classpath|--class-path|-p|--module-path|--add-modules|--add-opens|--add-exports|--add-reads|--limit-modules)
                        opts+=("$w" "${words[$((i + 1))]:-}")
                        i=$((i + 1))
                        ;;
                    -*) opts+=("$w") ;;
                    *) main=$w ;;
                esac
            else
                args+=("$w")
            fi
            i=$((i + 1))
        done
        if [ -z "$main" ] || [ ! -f "$d/j/$(echo "$main" | tr . /).class" ]; then
            echo "unparsed $f"
            return
        fi
        (cd "$d" && timeout 60 "$JDK/bin/java" -Xverify:all "${opts[@]}" -cp "$d/j" "$main" "${args[@]}") > "$d/run.j" 2>&1
        jc=$?
        (cd "$d" && timeout 60 "$JDK/bin/java" -Xverify:all "${opts[@]}" -cp "$d/m" "$main" "${args[@]}") > "$d/run.m" 2>&1
        mc=$?
        if [ $jc -ne $mc ]; then
            echo "runfail $f"
            return
        fi
    fi
    echo "pass $f"
}

export -f worker
export MERAPI JDK OUT

candidates | xargs -P "$JOBS" -I{} bash -c 'worker "$1"' _ {} > "$OUT/results.txt"

for k in pass reject runfail crash memory unparsed later negative; do
    printf '%-9s %s\n' "$k" "$(grep -c "^$k " "$OUT/results.txt")"
done
pass=$(grep -c '^pass ' "$OUT/results.txt")
fail=$(grep -c -e '^reject ' -e '^runfail ' -e '^crash ' -e '^memory ' -e '^unparsed ' "$OUT/results.txt")
total=$((pass + fail))
[ $total -gt 0 ] && echo "M2 pass rate: $pass/$total ($((100 * pass / total))%)"
echo "results: $OUT/results.txt"
