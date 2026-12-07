#!/usr/bin/env bash
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
jdt="${JDT_CORE:-$HOME/git/eclipse.jdt.core}"
jdk="${JDT_JDK:-/usr/lib/jvm/java-25-openjdk-amd64}"
bundles="${P2_BUNDLES:-$HOME/.m2/repository/p2/osgi/bundle}"
out="${JDT_BUILD:-$root/target/jdt}"

rm -rf "$out"
mkdir -p "$out/classes" "$out/annotation" "$out/patched"

cp=()
for dir in "$bundles"/*/; do
    name="$(basename "$dir")"
    case "$name" in
        *.source | org.eclipse.jdt.core* | org.eclipse.jdt.annotation* | junit-* | org.eclipse.swtbot*) continue ;;
    esac
    version="$(ls "$dir" | sort -V | tail -1)"
    for jar in "$dir$version"/*.jar; do
        [ -f "$jar" ] && cp+=("$jar")
    done
done
classpath="$(IFS=:; echo "${cp[*]}")"

sources=(
    "$jdt/org.eclipse.jdt.core.compiler.batch/src"
    "$jdt/org.eclipse.jdt.core/codeassist"
    "$jdt/org.eclipse.jdt.core/eval"
    "$jdt/org.eclipse.jdt.core/formatter"
    "$jdt/org.eclipse.jdt.core/dom"
    "$jdt/org.eclipse.jdt.core/search"
    "$jdt/org.eclipse.jdt.core/model"
    "$jdt/org.eclipse.jdt.core.tests.compiler/src"
)

"$jdk/bin/javac" -nowarn -d "$out/annotation" -source 1.8 -target 1.8 \
    $(find "$jdt/org.eclipse.jdt.annotation/src" -name '*.java') 2>&1 | grep -v '^warning\|^Note\|^[0-9]* warning' || true
(cd "$out/annotation" && "$jdk/bin/jar" cf ../org.eclipse.jdt.annotation.jar .)

tests_src="$jdt/org.eclipse.jdt.core.tests.compiler/src"
patched=()
while read -r file; do
    mkdir -p "$out/patched/$(dirname "$file")"
    cp "$tests_src/$file" "$out/patched/$file"
    patched+=("$file")
done < <(grep '^+++ ' "$here/merapi.patch" | sed 's|^+++ b/||; s|\t.*||')
patch -s -p1 -d "$out/patched" < "$here/merapi.patch"

files="$out/files.txt"
: > "$files"
for dir in "${sources[@]}"; do
    find "$dir" -name '*.java' >> "$files"
done
for file in "${patched[@]}"; do
    grep -v "^$tests_src/$file\$" "$files" > "$files.tmp" && mv "$files.tmp" "$files"
    echo "$out/patched/$file" >> "$files"
done
find "$here/src" -name '*.java' >> "$files"
grep -v "JDTCompilerAdapter.java\|/antadapter/\|/CheckDebugAttributes.java\|/core/tests/eval/" "$files" > "$files.tmp" && mv "$files.tmp" "$files"
mkdir -p "$out/bom"
while read -r file; do
    if [ "$(head -c 3 "$file" | od -An -tx1 | tr -d ' ')" = "efbbbf" ]; then
        copy="$out/bom/$(basename "$file")"
        tail -c +4 "$file" > "$copy"
        grep -v "^$file\$" "$files" > "$files.tmp" && mv "$files.tmp" "$files"
        echo "$copy" >> "$files"
    fi
done < <(grep -l $'^\xef\xbb\xbf' $(cat "$files") 2>/dev/null)

"$jdk/bin/javac" -nowarn -proc:none -encoding UTF-8 -XDignore.symbol.file \
    --add-exports java.base/jdk.internal.misc=ALL-UNNAMED \
    -cp "$classpath:$out/org.eclipse.jdt.annotation.jar:$jdt/org.eclipse.jdt.core.compiler.batch/lib/javax23api.jar" \
    -d "$out/classes" @"$files" > "$out/javac.log" 2>&1 || {
    grep -E 'error' "$out/javac.log" | head -40
    echo "compilation of the JDT tests failed, see $out/javac.log" >&2
    exit 1
}

for dir in "${sources[@]}"; do
    (cd "$dir" && find . -type f ! -name '*.java' ! -name '*.class' -exec cp --parents {} "$out/classes" \;)
done
cp -r "$jdt/org.eclipse.jdt.core.tests.compiler/workspace" "$out/workspace"
cp -r "$jdt/org.eclipse.jdt.core.tests.compiler/lib" "$out/lib"
mkdir -p "$out/classes/META-INF"
cp "$jdt/org.eclipse.jdt.core.tests.compiler/META-INF/MANIFEST.MF" "$out/classes/META-INF/"
echo "$classpath:$out/org.eclipse.jdt.annotation.jar:$out/classes" > "$out/classpath.txt"
echo "built $(find "$out/classes" -name '*.class' | wc -l) classes into $out"
