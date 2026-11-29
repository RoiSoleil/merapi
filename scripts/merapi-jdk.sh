#!/usr/bin/env bash
set -euo pipefail
if [ $# -ne 3 ]; then
  echo "usage: $0 <merapi executable> <jdk home> <output directory>" >&2
  exit 2
fi
MERAPI="$(cd "$(dirname "$1")" && pwd -P)/$(basename "$1")"
JDK="$(cd "$2" && pwd -P)"
[ -x "$MERAPI" ] || { echo "no Merapi executable at $1" >&2; exit 1; }
[ -x "$JDK/bin/java" ] || { echo "no JDK at $2" >&2; exit 1; }
[ ! -e "$3" ] || [ -L "$3/bin/javac" ] || [ -f "$3/bin/javac" ] || { echo "$3 exists and is not a Merapi JDK" >&2; exit 1; }
rm -rf "$3"
mkdir -p "$3"
OUT="$(cd "$3" && pwd -P)"
mkdir -p "$OUT/bin"
for entry in "$JDK"/*; do
  [ "$(basename "$entry")" = bin ] || ln -s "$entry" "$OUT/$(basename "$entry")"
done
for tool in "$JDK"/bin/*; do
  [ "$(basename "$tool")" = javac ] || ln -s "$tool" "$OUT/bin/$(basename "$tool")"
done
{
  echo '#!/usr/bin/env bash'
  printf 'JAVA_HOME=%q exec -a javac %q "$@"\n' "$JDK" "$MERAPI"
} > "$OUT/bin/javac"
chmod +x "$OUT/bin/javac"
echo "$OUT"
