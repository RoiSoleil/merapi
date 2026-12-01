#!/usr/bin/env bash
set -euo pipefail

clones="${1:?usage: $0 clones-dir [argfile-dir]}"
out="${2:-$clones/argfiles}"
java_home="${JAVA_HOME:?set JAVA_HOME to a JDK 21+}"
mkdir -p "$clones" "$out"
clones="$(cd "$clones" && pwd)"
out="$(cd "$out" && pwd)"

fetch() {
  local name="$1" repo="$2" ref="$3"
  [[ -e "$clones/$name/.fetched" ]] && return
  rm -rf "${clones:?}/$name"
  mkdir -p "$clones/$name"
  curl -fsSL "https://codeload.github.com/$repo/tar.gz/$ref" | tar xz -C "$clones/$name" --strip-components=1
  touch "$clones/$name/.fetched"
}

generated() {
  local dir="$1"
  if [[ ! -d "$dir/target/generated-sources" ]]; then
    (cd "$dir" && JAVA_HOME="$java_home" mvn -B -q generate-sources > "$dir/.generate.log" 2>&1)
  fi
  echo "$dir/target/generated-sources"
}

class_path() {
  local dir="$1"
  if [[ ! -s "$dir/.cp" ]]; then
    (cd "$dir" && JAVA_HOME="$java_home" mvn -B -q dependency:build-classpath \
      "-Dmdep.outputFile=$dir/.cp" -Dmdep.includeScope=compile > "$dir/.cp.log" 2>&1)
  fi
  cat "$dir/.cp"
}

argfile() {
  local name="$1" cp="$2" path_option="$3" release="$4"
  shift 4
  {
    if [[ $release != - ]]; then
      echo "--release"
      echo "$release"
    fi
    echo "-encoding"
    echo "UTF-8"
    echo "-proc:none"
    echo "-nowarn"
    echo "-XDsuppressNotes"
    echo "$path_option"
    echo "\"$cp\""
    find "$@" -name '*.java' | LC_ALL=C sort | sed 's/.*/"&"/'
  } > "$out/$name.args"
  echo "$out/$name.args"
}

fetch commons-lang apache/commons-lang 09a5310be6a5b9531e94b585cd251bd279ad2eb7
fetch commons-collections apache/commons-collections 68af493c1b1b2c03031a976436fed7eb6530783b
fetch jackson-core FasterXML/jackson-core 8155a6fb0832523909ea8fd8dd617334eb5d617a
fetch jackson-databind FasterXML/jackson-databind 7520abab34b926c4ff7773e524fcaa9b4342d7ed
fetch guava google/guava e641f0717a6122550231e89c4416513cc72bed72

argfile commons-lang "$(class_path "$clones/commons-lang")" -cp 8 "$clones/commons-lang/src/main/java"
if [[ ! -d "$clones/commons-lang/target/bench-main" ]]; then
  "$java_home/bin/javac" -d "$clones/commons-lang/target/bench-main" "@$out/commons-lang.args"
fi
argfile commons-lang-tests "$clones/commons-lang/target/bench-main:$(class_path "$clones/commons-lang")" -cp 8 \
  "$clones/commons-lang/src/test/java"
argfile commons-collections "$(class_path "$clones/commons-collections")" -cp 8 \
  "$clones/commons-collections/src/main/java"
argfile jackson-core "$(class_path "$clones/jackson-core")" --module-path - "$clones/jackson-core/src/main/java" \
  "$(generated "$clones/jackson-core")"
argfile jackson-databind "$(class_path "$clones/jackson-databind")" --module-path - \
  "$clones/jackson-databind/src/main/java" "$(generated "$clones/jackson-databind")"
argfile guava "$(class_path "$clones/guava/guava")" --module-path - "$clones/guava/guava/src"
