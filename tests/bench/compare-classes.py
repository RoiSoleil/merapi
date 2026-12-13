import argparse
import difflib
import subprocess
import sys
from pathlib import Path


def classes(root):
    names = {path.relative_to(root) for path in root.rglob("*.class") if path.is_file()}
    if not names:
        raise ValueError(f"No class files in {root}")
    return names


def declarations(javap, root, names):
    result = subprocess.run(
        [javap, "-J-Xmx768m", "-p", "-s", *(root / name for name in names)],
        stdout=subprocess.PIPE,
        text=True,
        timeout=120,
    )
    if result.returncode or not result.stdout.strip():
        raise RuntimeError(f"javap failed in {root} starting at {names[0]} (exit {result.returncode})")
    return result.stdout.splitlines(keepends=True)


def main():
    parser = argparse.ArgumentParser(description="Compare class lists and javap -p -s declarations.")
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--javap", default="javap")
    args = parser.parse_args()
    left, right = args.reference.resolve(), args.candidate.resolve()
    expected, actual = classes(left), classes(right)
    for name in sorted(expected - actual):
        print(f"Missing: {name}")
    for name in sorted(actual - expected):
        print(f"Extra: {name}")
    different = expected != actual
    names = sorted(expected & actual)
    for start in range(0, len(names), 200):
        batch = names[start : start + 200]
        a = declarations(args.javap, left, batch)
        b = declarations(args.javap, right, batch)
        if a != b:
            different = True
            sys.stdout.writelines(difflib.unified_diff(a, b, str(left), str(right)))
    print(f"Compared {len(names)} classes", file=sys.stderr)
    return int(different)


if __name__ == "__main__":
    sys.exit(main())
