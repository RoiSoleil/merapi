#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
java_home="${JAVA_HOME:?set JAVA_HOME to a JDK 21+}"
library_dir="${MERAPI_LIBRARY_DIR:-$root/target/release-jni}"
merapi_bin="${MERAPI_BIN:-$root/target/release/merapi}"
work="${MERAPI_IT_DIR:-$root/target/maven-it}"
library_cache="${MERAPI_CACHE_DIR:-$work/cache}"
runs="${RUNS:-3}"
big="${BIG:-0}"
copies="${COPIES:-0}"
mcp="${MCP_VERSION:-3.15.0}"
lombok="${LOMBOK_VERSION:-1.18.42}"
modes="${MODES:-javac merapi fork}"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x86_64 ;;
  Linux-aarch64) platform=linux-aarch64 ;;
  Darwin-arm64) platform=macos-aarch64 ;;
  Darwin-x86_64) platform=macos-x86_64 ;;
  *) platform=windows-x86_64 ;;
esac

rm -rf "$work"
mkdir -p "$work/repo" "$work/bin"
ln -s "$merapi_bin" "$work/bin/javac"
maven=(mvn -B -o -q "-Dmaven.repo.local=$work/repo" "-Dmaven.repo.local.tail=$HOME/.m2/repository" ${MVN_ARGS:-})
mapstruct_version=$(perl -ne 'print $1 if m#<mapstruct.version>([^<]+)<#' "$here/pom.xml")
mapstruct_jar="$work/repo/org/mapstruct/mapstruct/$mapstruct_version/mapstruct-$mapstruct_version.jar"
if [[ ! -f "$mapstruct_jar" ]]; then
  mapstruct_jar="$HOME/.m2/repository/org/mapstruct/mapstruct/$mapstruct_version/mapstruct-$mapstruct_version.jar"
fi

mkdir -p "$work/natives/$platform"
for library in libmerapi_jni.so libmerapi_jni.dylib merapi_jni.dll; do
  if [[ -f "$library_dir/$library" ]]; then
    cp "$library_dir/$library" "$work/natives/$platform/"
  fi
done
"${maven[@]}" -f "$root/java/merapi-maven/pom.xml" clean install "-Dmerapi.natives=$work/natives"
rm -rf "$root/java/merapi-maven/target"

generate_big() {
  local dir="$1/big"
  local src="$dir/src/main/java/org/merapi/it/big"
  mkdir -p "$src"
  cat > "$dir/pom.xml" <<'POM'
<?xml version="1.0" encoding="UTF-8"?>
<project xmlns="http://maven.apache.org/POM/4.0.0">
  <modelVersion>4.0.0</modelVersion>
  <parent>
    <groupId>org.merapi.it</groupId>
    <artifactId>reactor</artifactId>
    <version>1.0</version>
  </parent>
  <artifactId>big</artifactId>
  <dependencies>
    <dependency><groupId>org.merapi.it</groupId><artifactId>core</artifactId><version>1.0</version></dependency>
    <dependency><groupId>org.mapstruct</groupId><artifactId>mapstruct</artifactId><version>${mapstruct.version}</version></dependency>
    <dependency><groupId>org.projectlombok</groupId><artifactId>lombok</artifactId><version>${lombok.version}</version><scope>provided</scope></dependency>
    <dependency><groupId>org.immutables</groupId><artifactId>value</artifactId><version>${immutables.version}</version><scope>provided</scope></dependency>
  </dependencies>
  <build>
    <plugins>
      <plugin>
        <artifactId>maven-compiler-plugin</artifactId>
        <configuration>
          <annotationProcessorPaths>
            <path><groupId>org.projectlombok</groupId><artifactId>lombok</artifactId><version>${lombok.version}</version></path>
            <path><groupId>org.mapstruct</groupId><artifactId>mapstruct-processor</artifactId><version>${mapstruct.version}</version></path>
            <path><groupId>org.immutables</groupId><artifactId>value</artifactId><version>${immutables.version}</version></path>
          </annotationProcessorPaths>
        </configuration>
      </plugin>
    </plugins>
  </build>
</project>
POM
  add_module "$1" big
  local i
  for ((i = 0; i < big; i++)); do
    case $((i % 4)) in
      0)
        printf 'package org.merapi.it.big;\n\nimport java.util.List;\n\n@lombok.Value\n@lombok.Builder(toBuilder = true)\npublic class Item%d {\n    @lombok.NonNull\n    String name;\n    int count;\n    @lombok.Singular\n    List<String> labels;\n\n    public int weight() {\n        return name.length() * count + labels.size();\n    }\n}\n' "$i" > "$src/Item$i.java"
        ;;
      1)
        printf 'package org.merapi.it.big;\n\nimport java.util.Optional;\n\n@org.immutables.value.Value.Immutable\npublic interface Spec%d {\n    String id();\n\n    Optional<Integer> limit();\n\n    @org.immutables.value.Value.Default\n    default boolean enabled() {\n        return true;\n    }\n}\n' "$i" > "$src/Spec$i.java"
        ;;
      2)
        printf 'package org.merapi.it.big;\n\npublic class Bean%d {\n    private String title;\n    private long total;\n\n    public String getTitle() {\n        return title;\n    }\n\n    public void setTitle(String title) {\n        this.title = title;\n    }\n\n    public long getTotal() {\n        return total;\n    }\n\n    public void setTotal(long total) {\n        this.total = total;\n    }\n}\n' "$i" > "$src/Bean$i.java"
        printf 'package org.merapi.it.big;\n\n@org.mapstruct.Mapper\npublic interface Bean%dMapper {\n    @org.mapstruct.Mapping(target = "title", source = "name")\n    @org.mapstruct.Mapping(target = "total", source = "age")\n    Bean%d fromCustomer(org.merapi.it.core.Customer customer);\n}\n' "$i" "$i" > "$src/Bean${i}Mapper.java"
        ;;
      3)
        printf 'package org.merapi.it.big;\n\nimport java.util.List;\nimport java.util.stream.Collectors;\n\npublic final class Util%d {\n    private Util%d() {\n    }\n\n    public static String join(List<? extends CharSequence> parts) {\n        return parts.stream().map(CharSequence::toString).filter(s -> !s.isBlank()).collect(Collectors.joining(","));\n    }\n\n    public static int score(Object value) {\n        return switch (value) {\n            case Integer n when n > 10 -> n * 2;\n            case Integer n -> n;\n            case String s -> s.length();\n            default -> 0;\n        };\n    }\n}\n' "$i" "$i" > "$src/Util$i.java"
        ;;
    esac
  done
}

add_module() {
  perl -pi -e "s#<module>app</module>#<module>app</module>\\n    <module>$2</module>#" "$1/pom.xml"
}

now() {
  perl -MTime::HiRes=time -e 'printf "%d\n", time * 1000'
}

copies() {
  local k module
  for ((k = 1; k <= copies; k++)); do
    for module in core lombok mapstruct immutables; do
      cp -r "$1/$module" "$1/$module$k"
      perl -0pi -e "s#((?:<groupId>org\\.merapi\\.it</groupId>|</parent>)\\s*<artifactId>(?:core|lombok|mapstruct|immutables))</artifactId>#\${1}$k</artifactId>#g" \
        "$1/$module$k/pom.xml"
      add_module "$1" "$module$k"
    done
  done
}

for mode in $modes; do
  dir="$work/$mode"
  cp -r "$here" "$dir"
  rm -f "$dir/run.sh"
  if ((big > 0)); then
    generate_big "$dir"
  fi
  if ((copies > 0)); then
    copies "$dir"
  fi
  args=("-Dmcp.version=$mcp" "-Dlombok.version=$lombok")
  cache=()
  case $mode in
    merapi)
      args+=(-Pmerapi)
      cache=("MERAPI_CACHE_DIR=$library_cache")
      ;;
    fork)
      args+=(-Pfork "-Dmerapi.executable=$work/bin/javac")
      cache=("MERAPI_CACHE_DIR=$library_cache")
      ;;
  esac
  best=""
  for ((run = 0; run < runs; run++)); do
    start=$(now)
    (cd "$dir" && env ${cache[@]+"${cache[@]}"} "${maven[@]}" "${args[@]}" clean package -Dmaven.test.skip.exec=true)
    ms=$(($(now) - start))
    if [[ -z "$best" || $ms -lt $best ]]; then
      best=$ms
    fi
  done
  echo "$mode: best of $runs builds $best ms"
  "$java_home/bin/java" -cp "$(find "$dir" -path '*/target/classes' -o -path '*/target/test-classes' | sort | tr '\n' ':')$mapstruct_jar" \
    org.merapi.it.app.MainCheck
done

classes() {
  (cd "$work/$1" && find . -name '*.class' -path '*/target/*' | sort)
}

shapes() {
  (cd "$work/$1" && classes "$1" | xargs "$java_home/bin/javap" -p -s -constants | grep -v '^Compiled from')
}

status=0
for mode in $modes; do
  [[ $mode == javac ]] && continue
  if ! diff <(classes javac) <(classes "$mode") > "$work/$mode.diff"; then
    echo "$mode: not the class files of javac (see $work/$mode.diff)"
    status=1
    continue
  fi
  if diff <(shapes javac) <(shapes "$mode") > "$work/$mode.diff"; then
    echo "$mode: $(classes "$mode" | wc -l) class files, javap shapes identical to javac"
  else
    echo "$mode: javap shapes differ from javac (see $work/$mode.diff)"
    status=1
  fi
done
if [[ " $modes " == *" merapi "* && " $modes " == *" fork "* ]]; then
  different=0
  while IFS= read -r class; do
    cmp -s "$work/merapi/$class" "$work/fork/$class" || different=$((different + 1))
  done < <(classes merapi)
  echo "merapi in-process and fork: $different class files differ"
  ((different == 0)) || status=1
fi
exit $status
