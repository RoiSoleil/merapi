#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

if (($# == 0)); then
  echo "usage: $0 name=argfile..." >&2
  exit 2
fi

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
java_home="${JAVA_HOME:?set JAVA_HOME to a JDK 21+}"
merapi="${MERAPI_BIN:-$root/target/release/merapi}"
library="${MERAPI_LIBRARY:-$root/target/release-jni/libmerapi_jni.so}"
api_jar="${MERAPI_API_JAR:-$(ls -t "$root"/target/release-jni/build/merapi-jni-*/out/merapi-api.jar 2>/dev/null | head -1)}"
runs="${RUNS:-5}"
warm="${WARM:-15}"
warmup="${WARMUP:-5}"
modes="${MODES:-javac-cold merapi-cli javac-warm merapi-warm}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

"$java_home/bin/javac" -d "$work/bench" "$here/WarmBench.java"

measure() {
  local best="" line
  for ((run = 0; run < runs; run++)); do
    rm -rf "$work/out"
    mkdir -p "$work/out"
    /usr/bin/time -f '%e %U %S %M' -o "$work/time" "$@" > "$work/log" 2>&1 || {
      tail -20 "$work/log" >&2
      echo "failed: $*" >&2
      return 1
    }
    read -r wall user sys rss < "$work/time"
    line="$(awk -v w="$wall" -v u="$user" -v s="$sys" -v r="$rss" \
      'BEGIN { printf "%d %d %d", w * 1000, (u + s) * 1000, r / 1024 }')"
    if [[ -z "$best" || ${line%% *} -lt ${best%% *} ]]; then
      best="$line"
    fi
  done
  echo "$best"
}

warm_run() {
  local kind="$1" argfile="$2" extra=()
  if [[ $kind == merapi ]]; then
    extra=(-cp "$work/bench:$api_jar" "-Dmerapi.library=$library")
  else
    extra=(-cp "$work/bench")
  fi
  /usr/bin/time -f '%M' -o "$work/time" "$java_home/bin/java" "${extra[@]}" WarmBench "$kind" "$warm" "$warmup" \
    "$work/out" "@$argfile" > "$work/result" 2> "$work/log" || {
    tail -20 "$work/log" >&2
    echo "failed: $kind warm" >&2
    return 1
  }
  local rss
  rss=$(($(cat "$work/time") / 1024))
  sed -E "s/^first=([0-9]+) best=([0-9]+) median=([0-9]+) cpu=([0-9]+)$/\\2 \\4 $rss \\1 \\3/" "$work/result"
}

cell() {
  local wall cpu rss
  read -r wall cpu rss _ <<< "$1"
  echo "$wall ms / $cpu ms / $rss MB"
}

echo "load: $(cut -d' ' -f1-3 /proc/loadavg), $(nproc) CPUs, runs=$runs warm=$warm warmup=$warmup"
echo
echo "| project | files | javac cold | Merapi CLI | javac warm | Merapi in-process warm | CLI vs warm javac |"
echo "|---|---|---|---|---|---|---|"
for spec in "$@"; do
  name="${spec%%=*}"
  argfile="${spec#*=}"
  files=$(grep -c '\.java"\{0,1\}$' "$argfile" || true)
  declare -A cells=()
  for mode in $modes; do
    case $mode in
      javac-cold) cells[$mode]="$(measure "$java_home/bin/javac" -d "$work/out" "@$argfile")" ;;
      merapi-cli) cells[$mode]="$(measure env "JAVA_HOME=$java_home" timeout 600 "$merapi" -d "$work/out" "@$argfile")" ;;
      javac-warm) cells[$mode]="$(warm_run javac "$argfile")" ;;
      merapi-warm) cells[$mode]="$(warm_run merapi "$argfile")" ;;
    esac
  done
  speedup="-"
  if [[ -n "${cells[merapi-cli]:-}" && -n "${cells[javac-warm]:-}" ]]; then
    speedup="$(awk -v a="${cells[javac-warm]%% *}" -v b="${cells[merapi-cli]%% *}" 'BEGIN { printf "%.2fx", a / b }')"
  fi
  row="| $name | $files"
  for mode in javac-cold merapi-cli javac-warm merapi-warm; do
    if [[ -n "${cells[$mode]:-}" ]]; then
      row+=" | $(cell "${cells[$mode]}")"
    else
      row+=" | -"
    fi
  done
  echo "$row | $speedup |"
  unset cells
done
echo
echo "Cells: best wall / CPU (user + sys) of that run / peak RSS. Cold: best of $runs processes."
echo "Warm: best of iterations $warmup..$((warm - 1)) in one JVM through javax.tools (getTask on a standard file manager),"
echo "CPU of that iteration, peak RSS of the whole JVM."
