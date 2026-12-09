#!/usr/bin/env python3
import argparse
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

RETURNS = ["int", "String", "Object"]
IFACE_KINDS = ["abstract", "default", "static"]
CLASS_KINDS = ["abstract", "concrete", "static"]
SIGS = ["plain", "generic", "typevar"]
TARGETS = ["class", "abstract class", "interface", "record", "enum", "anonymous"]


def method(kind, ret, sig, in_iface):
    params = {"plain": "String s", "generic": "T t", "typevar": "E e"}[sig]
    tparams = "<T> " if sig == "generic" else ""
    value = {"int": "0", "String": '""', "Object": "null"}[ret]
    body = "{ return %s; }" % value
    if kind == "abstract":
        mods = "" if in_iface else "public abstract "
        return "%s%s%s m(%s);" % (mods, tparams, ret, params)
    if kind == "default":
        return "default %s%s m(%s) %s" % (tparams, ret, params, body)
    if kind == "static":
        return "%sstatic %s%s m(%s) %s" % ("" if in_iface else "public ", tparams, ret, params, body)
    return "public %s%s m(%s) %s" % (tparams, ret, params, body)


def supertype(name, spec):
    iface, kind, ret, sig = spec
    tp = "<E>" if sig == "typevar" else ""
    if iface:
        return "interface %s%s { %s }\n" % (name, tp, method(kind, ret, sig, True))
    abstract = "abstract " if kind == "abstract" else ""
    return "%sclass %s%s { %s }\n" % (abstract, name, tp, method(kind, ret, sig, False))


def use(name, spec, raw):
    if spec[3] == "typevar" and not raw:
        return name + "<String>"
    return name


def case_source(prefix, target, sup, ifaces, raws):
    out = []
    if sup is not None:
        out.append(supertype(prefix + "S", sup))
    for i, spec in enumerate(ifaces):
        out.append(supertype(prefix + "I%d" % i, spec))
    implements = ", ".join(use(prefix + "I%d" % i, s, raws[i]) for i, s in enumerate(ifaces))
    extends = use(prefix + "S", sup, raws[-1]) if sup is not None else None
    t = prefix + "T"
    if target == "interface":
        out.append("interface %s extends %s {}\n" % (t, implements))
    elif target == "record":
        out.append("record %s(int x) implements %s {}\n" % (t, implements))
    elif target == "enum":
        out.append("enum %s implements %s { A }\n" % (t, implements))
    elif target == "anonymous":
        base = prefix + "B"
        ext = (" extends " + extends) if extends else ""
        out.append("abstract class %s%s implements %s {}\n" % (base, ext, implements))
        out.append("class %s { Object o = new %s() { }; }\n" % (t, base))
    else:
        ext = (" extends " + extends) if extends else ""
        out.append("%s %s%s implements %s {}\n" % (target, t, ext, implements))
    return "".join(out)


def cases(rng, count):
    iface_specs = [
        (True, k, r, s)
        for k in IFACE_KINDS
        for r in RETURNS
        for s in SIGS
        if not (k == "static" and s == "typevar")
    ]
    class_specs = [
        (False, k, r, s)
        for k in CLASS_KINDS
        for r in RETURNS
        for s in SIGS
        if not (k == "static" and s == "typevar")
    ]
    seen = set()
    out = []
    while len(out) < count:
        target = rng.choice(TARGETS)
        n = rng.choice([1, 2, 2, 3]) if target in ("interface", "record", "enum") else rng.choice([1, 2])
        ifaces = tuple(rng.choice(iface_specs) for _ in range(n))
        sup = None
        if target in ("class", "abstract class", "anonymous") and rng.random() < 0.6:
            sup = rng.choice(class_specs)
        if target in ("class", "abstract class", "anonymous") and sup is None and n == 1:
            n = 2
            ifaces = ifaces + (rng.choice(iface_specs),)
        raws = tuple(rng.random() < 0.2 for _ in range(n + 1))
        key = (target, sup, ifaces, raws)
        if key in seen:
            continue
        seen.add(key)
        out.append(key)
    return out


def parse_ecj(text, work):
    problems = {}
    for block in text.split("----------\n"):
        m = re.match(r"\d+\. (ERROR|WARNING|INFO) in (\S+) \(at line (\d+)\)\n(.*?)\n(.*?)\n(.*)", block, re.S)
        if not m:
            continue
        name = os.path.basename(m.group(2))
        msg = m.group(6).strip().splitlines()[0]
        problems.setdefault(name, []).append("%s %s %s|%s|%s" % (m.group(1), m.group(3), m.group(5), msg, ""))
    return problems


def parse_raw(text):
    problems = {}
    for line in text.splitlines():
        m = re.match(r"(\S+\.java):(\d+):(\d+): (.*)", line)
        if m:
            problems.setdefault(os.path.basename(m.group(1)), []).append("%s:%s: %s" % (m.group(2), m.group(3), m.group(4)))
    return problems


def run(cmd, cwd):
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    return p.stdout + p.stderr


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--merapi", default=os.path.join(ROOT, "target/debug/merapi"))
    ap.add_argument("--jdt", default=os.path.join(ROOT, "target/jdt/classes"))
    ap.add_argument("--jdk", default=os.environ.get("JAVA_HOME", "/usr/lib/jvm/java-25-openjdk-amd64"))
    ap.add_argument("--count", type=int, default=400)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--release", default="21")
    ap.add_argument("--mode", choices=["ecj", "javac", "both"], default="both")
    ap.add_argument("--out", default=None)
    ap.add_argument("--memory", default="4G")
    args = ap.parse_args()
    rng = random.Random(args.seed)
    work = tempfile.mkdtemp(prefix="inherited-diff-")
    files = []
    sources = {}
    for i, (target, sup, ifaces, raws) in enumerate(cases(rng, args.count)):
        prefix = "C%04d" % i
        src = case_source(prefix, target, sup, ifaces, raws)
        name = prefix + "T.java"
        with open(os.path.join(work, name), "w") as f:
            f.write(src)
        files.append(name)
        sources[name] = src
    cap = ["systemd-run", "--user", "--scope", "-q", "-p", "MemoryMax=" + args.memory, "-p", "MemorySwapMax=0"]
    java = os.path.join(args.jdk, "bin", "java")
    javac = os.path.join(args.jdk, "bin", "javac")
    diffs = 0
    report = []
    if args.mode in ("ecj", "both"):
        common = ["-" + args.release, "-proceedOnError", "-nowarn", "-d", "none"]
        ecj = parse_ecj(run([java, "-cp", args.jdt, "org.eclipse.jdt.internal.compiler.batch.Main"] + common + files, work), work)
        mer = parse_ecj(run(cap + [args.merapi, "--mode=ecj"] + common + files, work), work)
        for name in files:
            a, b = ecj.get(name, []), mer.get(name, [])
            if a != b:
                diffs += 1
                report.append("=== ecj %s\n%s--- ecj\n%s\n--- merapi\n%s\n" % (name, sources[name], "\n".join(a), "\n".join(b)))
    if args.mode in ("javac", "both"):
        out = os.path.join(work, "classes")
        os.makedirs(out, exist_ok=True)
        common = ["--release", args.release, "-XDrawDiagnostics", "-nowarn", "-Xmaxerrs", "100000", "-d", out]
        jv = parse_raw(run([javac] + common + files, work))
        mer = parse_raw(run(cap + [args.merapi, "--mode=javac"] + common + files, work))
        for name in files:
            a, b = sorted(jv.get(name, [])), sorted(mer.get(name, []))
            if a != b:
                diffs += 1
                report.append("=== javac %s\n%s--- javac\n%s\n--- merapi\n%s\n" % (name, sources[name], "\n".join(a), "\n".join(b)))
    text = "\n".join(report)
    if args.out:
        with open(args.out, "w") as f:
            f.write(text)
    else:
        sys.stdout.write(text)
    print("cases %d, diffs %d" % (len(files), diffs))
    shutil.rmtree(work, ignore_errors=True)
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main())
