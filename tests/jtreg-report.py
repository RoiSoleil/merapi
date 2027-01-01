import sys
from pathlib import Path


def explicit_compilations(root):
    for path in (root / "merapi/work/tools/javac").rglob("*.jtr"):
        name = None
        with path.open(errors="replace") as stream:
            for line in stream:
                if line.startswith("test="):
                    name = line[5:].strip().replace(r"\#", "#")
                if name and line.startswith("reason: User specified action: run compile"):
                    yield name
                    break


def report(root):
    invoked = set((root / "invocations.txt").read_text().splitlines())
    results = {}
    for line in (root / "results.txt").read_text().splitlines():
        name, reference, candidate = line.split()
        if name in results or "MISSING" in (reference, candidate):
            raise SystemExit(f"Incomplete or duplicate result: {name}")
        results[name] = (reference, candidate)
    eligible = {name for name, (ref, _) in results.items() if ref == "Passed"}
    if not eligible or not eligible.intersection(invoked):
        raise SystemExit("No successful reference tests with recorded Merapi invocations")
    failures = {name for name in eligible if results[name][1] != "Passed"}
    direct = eligible.intersection(invoked, explicit_compilations(root))
    print("### jtreg tools/javac (stock harness)")
    print(f"Tests reported: {len(results)}. Passed with javac: {len(eligible)}.")
    print(f"Passed with both: {len(eligible - failures)}. Differences: {len(failures)}.")
    print(f"Reference passes with a recorded Merapi invocation: {len(eligible & invoked)}.")
    print(f"Tests with an explicit @compile action: {len(direct - failures)}/{len(direct)} passed.")
    print("Invocations include building test drivers. In-process compiler calls still use javac.")
    (root / "failures.txt").write_text("".join(f"{name}\n" for name in sorted(failures)))
    return bool(failures)


if __name__ == "__main__":
    sys.exit(report(Path(sys.argv[1])))
