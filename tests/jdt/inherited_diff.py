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


def supertype(name, spec, parents=(), empty=False):
    iface, kind, ret, sig = spec
    tp = "<E>" if sig == "typevar" else ""
    if iface:
        ext = (" extends " + ", ".join(parents)) if parents else ""
        body = "" if empty else method(kind, ret, sig, True)
        return "interface %s%s%s { %s }\n" % (name, tp, ext, body)
    abstract = "abstract " if kind == "abstract" else ""
    return "%sclass %s%s { %s }\n" % (abstract, name, tp, method(kind, ret, sig, False))


def use(name, spec, raw):
    if spec[3] == "typevar" and not raw:
        return name + "<String>"
    return name


def parent_use(name, child, parent, how):
    if parent[3] != "typevar" or how == "raw":
        return name
    if child[3] == "typevar" and how == "var":
        return name + "<E>"
    return name + "<String>"


def case_source(prefix, target, sup, ifaces, raws, hier=None):
    out = []
    if sup is not None:
        out.append(supertype(prefix + "S", sup))
    parents, empties, order, listed = hier or ({}, set(), list(range(len(ifaces))), list(range(len(ifaces))))
    for i in order:
        spec = ifaces[i]
        ps = [parent_use(prefix + "I%d" % j, spec, ifaces[j], how) for j, how in parents.get(i, ())]
        out.append(supertype(prefix + "I%d" % i, spec, ps, i in empties))
    implements = ", ".join(use(prefix + "I%d" % i, ifaces[i], raws[i]) for i in listed)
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


def hierarchy(hrng, ifaces):
    n = len(ifaces)
    rank = list(range(n))
    hrng.shuffle(rank)
    parents = {}
    for i in range(n):
        lower = [j for j in range(n) if rank[j] < rank[i]]
        if lower and hrng.random() < 0.6:
            k = 1 if len(lower) == 1 or hrng.random() < 0.7 else 2
            parents[i] = [(j, hrng.choice(["var", "var", "string", "raw"])) for j in hrng.sample(lower, k)]
    extended = {j for ps in parents.values() for j, _ in ps}
    empties = {i for i in extended if hrng.random() < 0.2}
    listed = [i for i in range(n) if i not in extended or hrng.random() < 0.3]
    hrng.shuffle(listed)
    order = list(range(n))
    hrng.shuffle(order)
    return parents, empties, order, listed


def iface_specs():
    return [
        (True, k, r, s)
        for k in IFACE_KINDS
        for r in RETURNS
        for s in SIGS
        if not (k == "static" and s == "typevar")
    ]


def cases(rng, count):
    ifspecs = iface_specs()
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
        n = rng.choice([1, 2, 2, 3, 4]) if target in ("interface", "record", "enum") else rng.choice([1, 2, 2, 3])
        ifaces = tuple(rng.choice(ifspecs) for _ in range(n))
        sup = None
        if target in ("class", "abstract class", "anonymous") and rng.random() < 0.6:
            sup = rng.choice(class_specs)
        if target in ("class", "abstract class", "anonymous") and sup is None and n == 1:
            n = 2
            ifaces = ifaces + (rng.choice(ifspecs),)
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
    ap.add_argument("--hierarchy", type=float, default=0.5)
    ap.add_argument("--identity-hash", choices=["constant", "default"], default="constant")
    args = ap.parse_args()
    rng = random.Random(args.seed)
    hrng = random.Random(args.seed * 7919 + 17)
    work = tempfile.mkdtemp(prefix="inherited-diff-")
    files = []
    sources = {}
    for i, (target, sup, ifaces, raws) in enumerate(cases(rng, args.count)):
        prefix = "C%04d" % i
        hier = None
        if hrng.random() < args.hierarchy:
            if len(ifaces) == 2 and hrng.random() < 0.5:
                ifaces = ifaces + (hrng.choice(iface_specs()),)
                raws = raws[:-1] + (hrng.random() < 0.2,) + raws[-1:]
            if len(ifaces) > 1:
                hier = hierarchy(hrng, ifaces)
        src = case_source(prefix, target, sup, ifaces, raws, hier)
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
        hashing = []
        if args.identity_hash == "constant":
            hashing = ["-J-XX:+UnlockExperimentalVMOptions", "-J-XX:hashCode=2"]
        jv = parse_raw(run([javac] + hashing + common + files, work))
        mer = parse_raw(run(cap + [args.merapi, "--mode=javac"] + common + files, work))
        for name in files:
            a, b = jv.get(name, []), mer.get(name, [])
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
