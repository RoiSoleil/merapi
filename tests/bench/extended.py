import argparse
import json
import os
from pathlib import Path


PROJECTS = (
    "assertj",
    "gson",
    "jetty-util",
    "jsoup",
    "mockito",
)


def quote(value):
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'


def arguments(root, project):
    manifest = json.loads((root / "args" / f"{project}.json").read_text(encoding="utf-8"))
    args = list(manifest["options"])
    for key, option in (("module_path", "--module-path"), ("classpath", "-cp")):
        if manifest[key]:
            args.extend([option, os.pathsep.join(str((root / p).resolve(strict=True)) for p in manifest[key])])
    sources = list(manifest["fichiers"])
    if manifest["module_path"]:
        sources.extend(manifest["module_info"])
    if not sources:
        raise ValueError(f"No sources for {project}")
    return args + [str((root / p).resolve(strict=True)) for p in sources]


def main():
    parser = argparse.ArgumentParser(
        description="Build javac and Merapi argument files from a local corpus with args/*.json, src/ and jars/."
    )
    parser.add_argument("corpus", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("projects", nargs="*", default=PROJECTS)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    for project in options.projects:
        if not project or Path(project).name != project:
            parser.error(f"Invalid project name: {project}")
        args = arguments(options.corpus.resolve(), project)
        path = options.output / f"{project}.args"
        path.write_text("".join(quote(arg) + "\n" for arg in args), encoding="utf-8")
        print(path)


if __name__ == "__main__":
    main()
