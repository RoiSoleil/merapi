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

compile_steps() {
    awk '
        {
            sub(/\r$/, "")
            end = sub(/[[:space:]]*\*\/[[:space:]]*$/, "")
            sub(/^[[:space:]]*(\/\*+|\*|\/\/)?[[:space:]]*/, "")
        }
        /^@test([[:space:]]|$)/ { if (++tests > 1) exit 1; active = 1 }
        !active { next }
        end { active = 0 }
        /^@/ { continued = 0 }
        /^@clean/ { exit 1 }
        $1 == "@run" && $2 == "compile" { sub(/^@run[[:space:]]+compile/, "@compile") }
        /^@run/ { if (++runs > 1) exit 1 }
        /^@compile/ {
            if (runs || $1 != "@compile" || NF < 2) exit 1
            i = 2
            while (i <= NF && $i ~ /^(-parameters|-g|-g:none)$/) i++
            if (i > NF) exit 1
            for (; i <= NF; i++)
                if ($i !~ /^([[:alnum:]_$-]+\/)*[[:alnum:]_$][[:alnum:]_$-]*\.java$/) exit 1
            $1 = ""
            print substr($0, 2)
            continued = 1
            next
        }
        continued && NF { exit 1 }
    ' "$1"
}

compile() {
    local dest=$1 step
    local -a sources flags
    shift
    if [ -z "$steps" ]; then
        "$@" -nowarn -d "$dest" "$f"
        return
    fi
    while IFS= read -r step; do
        read -r -a sources <<< "$step"
        flags=()
        while [[ ${sources[0]} == -* ]]; do
            flags+=("${sources[0]}")
            sources=("${sources[@]:1}")
        done
        "$@" -nowarn -d "$dest" -cp "$dest" -sourcepath "${f%/*}" "${flags[@]}" "${sources[@]/#/"${f%/*}/"}" || return
    done <<< "$steps"
}

worker() {
    f=$1
    id=$(printf '%s' "$f" | md5sum | cut -c1-12)
    d="$OUT/work/$id"
    rm -rf "$d"
    mkdir -p "$d/j" "$d/m"
    run=$(grep -m1 -o '@run main.*' "$f")
    steps=$(compile_steps "$f") || steps=""
    if [ "$steps" = "${f##*/}" ]; then
        steps=""
    fi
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
        if [ -n "$steps" ] && [ "${main##*.}.java" = "${f##*/}" ] &&
            [[ " ${steps//$'\n'/ } " != *" ${f##*/} "* ]]; then
            steps+=$'\n'"${f##*/}"
        fi
    fi
    if ! compile "$d/j" "$JDK/bin/javac" > "$d/javac.txt" 2>&1; then
        echo "negative $f"
        return
    fi
    JAVA_HOME="$JDK" compile "$d/m" systemd-run --user --scope -q -p MemoryMax=${MERAPI_MEMORY_MAX:-2G} -p MemorySwapMax=0 timeout 60 "$MERAPI" > "$d/merapi.txt" 2>&1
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
    if [ -n "$run" ]; then
        if [ -z "$main" ] || [ ! -f "$d/j/${main//.//}.class" ]; then
            echo "unparsed $f"
            return
        fi
        if [ ! -f "$d/m/${main//.//}.class" ]; then
            echo "runfail $f"
            return
        fi
        (cd "$d" && timeout 60 "$JDK/bin/java" -Xverify:all "-Dtest.classes=$d/j" "-Dtest.src=${f%/*}" "${opts[@]}" -cp "$d/j" "$main" "${args[@]}") > "$d/run.j" 2>&1
        jc=$?
        if [[ ${words[0]} == */fail* ]]; then
            if [ "$jc" -ne 1 ]; then
                echo "unparsed $f"
                return
            fi
        elif [ "$jc" -ne 0 ]; then
            echo "unparsed $f"
            return
        fi
        (cd "$d" && timeout 60 "$JDK/bin/java" -Xverify:all "-Dtest.classes=$d/m" "-Dtest.src=${f%/*}" "${opts[@]}" -cp "$d/m" "$main" "${args[@]}") > "$d/run.m" 2>&1
        mc=$?
        if [ $jc -ne $mc ]; then
            echo "runfail $f"
            return
        fi
    fi
    echo "pass $f"
}

export -f worker compile_steps compile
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
