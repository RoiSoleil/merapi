use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk;

const ANNOTATIONS: &str = r#"import java.lang.annotation.*;
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TA {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TB {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TC {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TD {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TE {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TF {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @Repeatable(Conts.class) @interface Rep {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface Conts { Rep[] value(); }
"#;

const BASE: &str = r#"import java.util.List;
import java.util.Map;
import java.util.function.*;
interface Tri<P, Q, R> { Object apply(P a, Q b, R c); }
class P {
    void mref(Object o) {
        IntFunction<String[]> a1 = @TA String[] :: new;
        IntFunction<String[]> a2 = String @TB [] :: new;
        IntFunction<String[][]> a4 = @TA String[][] :: new;
        IntFunction<String[][]> a5 = String @TB [][] :: new;
        IntFunction<String[][]> a6 = String[] @TB [] :: new;
        IntFunction<String[][][]> a7 = @TA String[][][] :: new;
        IntFunction<String[][]> a8 = @TA String[] @TB [] :: new;
        IntFunction<int[]> a9 = @TA int[] :: new;
        IntFunction<Outer.Inner[]> q1 = @TA Outer.Inner[] :: new;
        IntFunction<Outer.Inner[][]> q2 = @TA Outer.Inner[][] :: new;
        IntFunction<Outer.Inner[]> qDims = Outer.Inner @TB [] :: new;
        IntFunction<Outer.Mid.Deep[]> qDeep = @TA Outer.Mid.Deep[] :: new;
        IntFunction<Outer.NonStatic[]> qNS = @TA Outer.NonStatic[] :: new;
        Supplier<Object> r1 = ((@TA String @TB []) o) :: clone;
    }
    Object qualLocal() {
        @TA Outer.NonStatic[] v = null;
        return v;
    }
    Object qualCast(Object o) { return (@TA Outer.NonStatic[]) o; }
    Object qualCreated(int n) { return new @TA Outer.NonStatic[n]; }
    boolean qualInst(Object o) {
        if (o instanceof @TA Outer.NonStatic[] p) return p.length > 0;
        return false;
    }
    boolean inst(Object o) {
        if (o instanceof @TA String @TB [] p) return p.length > 0;
        return o instanceof @TA String @TB [] || o instanceof @TB String[][];
    }
    Object arr(int n, int m) {
        Object a = new @TA String @TB [n];
        Object b = new String @TA [n] @TB [m];
        Object c = new @TC @TA String[n];
        return new @TA String @TB [n][];
    }
    @Rep @Rep String @Rep [] field;
    @Rep @Rep String @Rep [] ret() { return null; }
    void rep() {
        @Rep @Rep String @Rep [] @Rep [] local = null;
        Object o = (@Rep @Rep String @Rep []) null;
        Object p = new @Rep @Rep String @Rep [2];
    }
    void multi() {
        @TA int @TB [] x = null, y = null;
        @TB String @TA [] a = null, b = null;
        @TA String[] p = null, q = null;
    }
    Function<String[], String> fieldLambda = (@TA String @TB [] s) -> s[0];
    Function<List<String>, String> fieldLambdaSur = (@TA List<@TB String> s) -> s.get(0);
    Function<String[][], String> fieldLambdaMulti = (@TA String @TB [] @TC [] s) -> s[0][0];
    Function<List<String>[], String> fieldLambdaTaDim = (@TA List<@TB String> @TC [] s) -> s[0].get(0);
    Function<List<String>[], String> fieldLambdaTargDim = (List<@TB String> @TC [] s) -> s[0].get(0);
    Function<List<String[]>, String> fieldLambdaNested = (@TA List<@TB String @TC []> s) -> s.get(0)[0];
    Function<String[][][], String> fieldLambdaMulti3 = (@TA String @TB [] @TC [] @TD [] s) -> s[0][0][0];
    Function<Map<String, Integer>, String> fieldLambdaSiblings = (@TA Map<@TB String, @TC Integer> s) -> "";
    Function<String[], String> fieldLambdaSamePath = (@TA String @TB @TC [] s) -> s[0];
    Function<String[][], String> fieldLambdaDeclDim = (@TA String[] @TB [] s) -> s[0][0];
    static Function<List<String>, String> staticLambdaSur = (@TA List<@TB String> s) -> s.get(0);
    BiFunction<String[], String[], String> fieldBiBoth = (@TA String @TB [] a, @TC String @TD [] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiPrecOnly = (@TA String[] a, @TC String[] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiDimsOnly = (String @TA [] a, String @TB [] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiSecondPrecOnly = (String[] a, @TC String[] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiSecondBoth = (String[] a, @TC String @TD [] b) -> a[0] + b[0];
    BiFunction<String[], String[], String> fieldBiFirstBothSecondPrecOnly = (@TA String @TB [] a, @TC String[] b) -> a[0] + b[0];
    BiFunction<String[][], String[], String> fieldBiMultiBoth = (@TA String @TB [] @TC [] a, @TD String @TA [] b) -> a[0][0] + b[0];
    BiFunction<List<String>, String[], String> fieldBiTargBoth = (@TA List<@TB String> a, @TC String @TD [] b) -> a.get(0) + b[0];
    Tri<String[], String[], String[]> fieldTriBoth = (@TA String @TB [] a, @TC String @TD [] b, @TE String @TF [] c) -> a[0] + b[0] + c[0];
    BiFunction<String[], String[], String> localBiBoth() {
        BiFunction<String[], String[], String> f = (@TA String @TB [] a, @TC String @TD [] b) -> a[0] + b[0];
        return f;
    }
    Function<String[], String> localLambda() {
        Function<String[], String> l = (@TA String @TB [] s) -> s[0];
        return l;
    }
    Function<List<String>, String> localLambdaSur() {
        return (@TA List<@TB String> s) -> s.get(0);
    }
    Object castNull() { return (@TA String @TB []) null; }
    @TA @TB String dupField;
    @TA @TB String dupRet() { return null; }
    String dupParams(@TA @TB String p, @TA @TB @TC String q) {
        @TA @TB String local2 = null;
        @TA @TB @TC String local3 = null;
        @TA @TB String[] localArr = null;
        @TA @TB List<@TC String> mixed = null;
        @TA String @TB [] dims = null;
        return local2 + local3 + p + q;
    }
    void dupMulti() {
        @TA @TB String a = null, b = null;
        @TA List<@TB @TC String> x = null, y = null;
    }
    void dupForEach(List<String> l) {
        for (@TA @TB String s : l) {
            s.length();
        }
    }
    boolean dupPattern(Object o) {
        if (o instanceof @TA @TB String p) return p.length() > 0;
        return false;
    }
    boolean flowAnd(Object o) {
        return o instanceof @TA String @TB [] p && p.length > 0;
    }
    boolean flowOrRightAnd(Object o) {
        return o instanceof Integer || (o instanceof @TA String @TB [] p && p.length > 0);
    }
    boolean flowOrRightStandalone(Object o) {
        return o instanceof Integer || o instanceof @TA String @TB [] p;
    }
    boolean flowOrLeftUnused(Object o) {
        return o instanceof @TA String @TB [] p || o instanceof Integer;
    }
    boolean flowTernary(Object o) {
        return o instanceof @TA String @TB [] p ? p.length > 0 : false;
    }
    boolean flowWhile(Object o) {
        int n = 0;
        while (o instanceof @TA String @TB [] p && p.length > 0) { n += p.length; break; }
        return n > 0;
    }
    boolean flowNegPreserved(Object o) {
        if (!(o instanceof @TA String @TB [] p)) return false;
        return p.length > 0;
    }
    boolean flowNegPreservedDup(Object o) {
        if (!(o instanceof @TA @TB String p)) return false;
        return p.length() > 0;
    }
    boolean flowIfOrCond(Object o) {
        if (o instanceof @TA String @TB [] p || o instanceof Integer) return true;
        return false;
    }
    boolean flowIfOrRight(Object o) {
        if (o instanceof Integer || (o instanceof @TA String @TB [] p && p.length > 0)) return true;
        return false;
    }
    boolean flowWhileTryFin(Object o) {
        int n = 0;
        while (o instanceof @TA String @TB [] p && p.length > 0) {
            try { n += p.length; } finally { n++; }
        }
        return n > 0;
    }
    boolean tryFinPatBefore(Object o) {
        if (o instanceof @TA String @TB [] p) {
            try { return p.length > 0; } finally { }
        }
        return false;
    }
    boolean tryFinPatInside(Object o) {
        try {
            if (o instanceof @TA String @TB [] p) return p.length > 0;
        } finally { }
        return false;
    }
    void assertPatAnd(Object o) {
        assert o instanceof @TA String @TB [] p && p.length > 0;
    }
    void assertPatOrRight(Object o, boolean b) {
        assert b || o instanceof @TA String @TB [] p && p.length > 0;
    }
    void assertPatNot(Object o) {
        assert !(o instanceof @TA String @TB [] p && p.length > 0);
    }
    void assertPatOrRightStandalone(Object o) {
        assert o instanceof Integer || o instanceof @TA String @TB [] p;
    }
    void dupResource() {
        try (@TA @TB RL r = new RL()) {
        } catch (Exception e) {
        }
    }
    void dupLambdaBody() {
        Runnable r = () -> { @TA @TB String inner = null; };
    }
    static class RL implements AutoCloseable {
        public void close() {
        }
    }
    BiFunction<String[], String[], String> fieldBiVarBoth = (@TA String @TB [] a, @TC String... rest) -> a[0] + rest[0];
    BiFunction<List<String>, String[], String> fieldBiVarInnerFirst = (@TA List<@TB String> a, @TC String... rest) -> a.get(0) + rest[0];
    BiFunction<String[], List<String>[], String> fieldBiVarTarg = (@TA String @TB [] a, @TC List<@TD String>... rest) -> a[0] + rest[0].get(0);
    BiFunction<String[], String[][], String> fieldBiVarPrecDims = (@TA String @TB [] a, @TC String @TD []... rest) -> a[0] + rest[0][0];
    Function<String[], String> fieldFnVar = (@TA String... all) -> all[0];
    BiFunction<String[], String[], String> fieldBiVarAnnoArr = (@TA String @TB [] a, String @TC ... rest) -> a[0] + rest[0];
    Tri<String[], String[], String[]> fieldTriVar = (@TA String @TB [] a, String[] b, @TC String... rest) -> a[0] + b[0] + rest[0];
    Object localBiVar() {
        BiFunction<String[], String[], String> f = (@TA String @TB [] a, @TC String... rest) -> a[0] + rest[0];
        return f;
    }
}
class Outer {
    static class Inner {
    }
    class NonStatic {
    }
    static class Mid {
        static class Deep {
        }
    }
}
class PCap {
    String capParams() {
        @TA String s = "x";
        @TA List<String> l = List.of(s);
        Supplier<String> f = () -> s + l.get(0);
        Function<String, String> g = (@TB String t) -> t + s;
        BiFunction<String, String, String> h = (@TB String a, @TC String b) -> a + b + s;
        return f.get() + g.apply("y") + h.apply("a", "b");
    }
    String capNested() {
        @TA String s = "x";
        Function<String, String> outer = (@TB String t) -> {
            Function<String, String> inner = (@TC String u) -> u + t + s;
            return inner.apply("z");
        };
        return outer.apply("y");
    }
    String capThis() {
        @TA String s = "x";
        Function<String, String> f = (@TB String t) -> t + s + toString();
        return f.apply("y");
    }
}
"#;

const BOTH: &str = r#"import java.util.function.*;
class PExtra {
    void mref() {
        IntFunction<String[]> a3 = @TA String @TB [] :: new;
        IntFunction<Outer.Inner[]> q3 = @TA Outer.Inner @TB [] :: new;
    }
}
"#;

const FLIP27: &str = r#"import java.util.List;
class FlipA {
    boolean first(Object o) {
        if (o instanceof @TA String @TB [] p) return p.length > 0;
        return false;
    }
    boolean second(Object o) {
        if (o instanceof @TA String @TB [] p) return p.length > 0;
        return false;
    }
}
class FlipB {
    boolean threePaths(Object o) {
        if (o instanceof @TA String @TB [] @TC [] p) return p.length > 0;
        return false;
    }
}
class FlipC {
    boolean samePlusDim(Object o) {
        if (o instanceof @TA @TB String @TC [] p) return p.length > 0;
        return false;
    }
}
class FlipD {
    boolean samePath(Object o) {
        if (o instanceof @TA @TB String p) return p.length() > 0;
        return false;
    }
}
class FlipE {
    boolean wildFirst(Object o) {
        if (o instanceof @TA List<@TB ?> p) return p.size() > 0;
        return false;
    }
    boolean wildSecond(Object o) {
        if (o instanceof @TA List<@TB ?> p) return p.size() > 0;
        return false;
    }
}
class FlipF {
    boolean twoInOne(Object o) {
        if (o instanceof @TA String @TB [] p) return p.length > 0;
        if (o instanceof @TC String @TD [] q) return q.length > 0;
        return false;
    }
}
class FlipG {
    boolean repLast(Object o) {
        if (o instanceof @Rep @Rep String @Rep [] p) return p.length > 0;
        return false;
    }
}
class FlipH {
    boolean switchLast(Object o) {
        return switch (o) {
            case @TA String @TB [] p -> p.length > 0;
            default -> false;
        };
    }
}
class FlipI {
    record R(String[] s) {}
    boolean recLast(Object o) {
        return o instanceof R(@TA String @TB [] p) && p.length > 0;
    }
}
class FlipJ {
    boolean patThenLocal(Object o) {
        if (o instanceof @TA String @TB [] p) return p.length > 0;
        int x = 1;
        return x > 0;
    }
}
class FlipK {
    boolean ifForm(Object o) {
        if (o instanceof @TA String @TB [] p) return p.length > 0;
        return false;
    }
    boolean andForm(Object o) {
        return o instanceof @TA String @TB [] p && p.length > 0;
    }
}
class FlipL {
    FlipL(Object o) {
        if (o instanceof @TA String @TB [] p) System.out.println(p.length);
    }
}
class FlipM {
    boolean classLit(Object o) {
        Object c1 = Object.class;
        if (o instanceof @TA String @TB [] p) return p.length > 0 && java.util.HashMap.class != null;
        return false;
    }
}
class FlipP {
    boolean parenLength(Object o) {
        if (o instanceof @TA String @TB [] p) return ((String[])o).length > 0 && (p).length > 0;
        return false;
    }
}
"#;

const BLOCKINIT: &str = r#"import java.util.function.*;
class BlockInstLocal {
    {
        Function<String[], String> f = (@TA String @TB [] s) -> s[0];
        f.apply(new String[0]);
    }
}
class BlockInstField {
    Function<String[], String> hold;
    {
        hold = (@TA String @TB [] s) -> s[0];
    }
}
class BlockInstMulti {
    {
        Function<String[][], String> f = (@TA String @TB [] @TC [] s) -> s[0][0];
        f.apply(new String[0][0]);
    }
}
class BlockStatLocal {
    static {
        Function<String[], String> f = (@TA String @TB [] s) -> s[0];
        f.apply(new String[0]);
    }
}
class BlockStatField {
    static Function<String[], String> hold;
    static {
        hold = (@TA String @TB [] s) -> s[0];
    }
}
class BlockStatMulti {
    static {
        Function<String[][], String> f = (@TA String @TB [] @TC [] s) -> s[0][0];
        f.apply(new String[0][0]);
    }
}
"#;

fn normalize_pool(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '#' {
            let mut lookahead = chars.clone();
            if lookahead.next().is_some_and(|d| d.is_ascii_digit()) {
                for d in lookahead.by_ref() {
                    if !d.is_ascii_digit() {
                        break;
                    }
                }
                chars = lookahead;
                out.push('#');
                continue;
            }
        }
        out.push(c);
    }
    out
}

fn type_annotation_entries(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut member = String::from("<class>");
    let mut attribute: Option<(String, usize)> = None;
    for line in text.lines() {
        let stripped = line.trim();
        let indent = line.len() - line.trim_start().len();
        if indent == 2
            && (stripped.ends_with(';') || stripped.ends_with('{'))
            && !stripped.starts_with('#')
        {
            member = stripped.to_string();
            attribute = None;
            continue;
        }
        if let Some((name, at)) = &attribute {
            if indent > *at && !stripped.is_empty() {
                out.push(format!("{member} | {name} {}", normalize_pool(stripped)));
                continue;
            }
            attribute = None;
        }
        if matches!(
            stripped,
            "RuntimeVisibleTypeAnnotations:"
                | "RuntimeInvisibleTypeAnnotations:"
                | "LocalVariableTypeTable:"
        ) {
            if indent == 0 {
                member = String::from("<class>");
            }
            attribute = Some((stripped.to_string(), indent));
            out.push(format!("{member} | {stripped}"));
        }
    }
    out
}

fn dump(jdk: &jdk::Jdk, classes: &Path) -> BTreeMap<String, Vec<String>> {
    let mut files = Vec::new();
    fn collect(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, base, out);
            } else if path.extension().is_some_and(|ext| ext == "class") {
                out.push(path.strip_prefix(base).unwrap().to_path_buf());
            }
        }
    }
    collect(classes, classes, &mut files);
    files.sort();
    let mut result = BTreeMap::new();
    for file in files {
        let output = Command::new(jdk.tool("javap"))
            .arg("-v")
            .arg("-p")
            .arg(classes.join(&file))
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let entries = type_annotation_entries(&text);
        if !entries.is_empty() {
            result.insert(file.to_string_lossy().replace('\\', "/"), entries);
        }
    }
    result
}

const INNER_ARRAY_MEMBERS: &str = r#"import java.lang.annotation.*;
import java.util.List;
@Retention(RetentionPolicy.RUNTIME)
@Target({ElementType.TYPE_USE, ElementType.FIELD, ElementType.METHOD, ElementType.PARAMETER})
@interface Both {}
class Members {
    class In {
        class Deep {}
        class Gen<Q> {}
    }
    static class Nested {}
    @TA In plain;
    @TA In[] one;
    @TA In.Deep[][] two;
    In.@TA Deep[] inside;
    @TA In[] @TB [] dims;
    @TA In after[], none;
    @Both In[] both;
    @TA Nested[] nested;
    @TA In.Gen<@TB In>[] generic;
    List<@TA In[]> argument;
    Members(@TA In[] a) {}
    @TA In[] result(@TA In[] a, In.@TA Deep[] b, @TB In... c) { return a; }
    @Both In[][] declared(@Both In[] a) { return null; }
    record Point(@TA In[] x, @Both In[] y, @TA In... z) {}
    interface Shape { @TA In[] sides(); }
}
"#;

#[test]
fn inner_array_members_match_every_javac() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        std::fs::write(root.join("Ann.java"), ANNOTATIONS).unwrap();
        std::fs::write(root.join("Members.java"), INNER_ARRAY_MEMBERS).unwrap();
        let compile = |out: &str, command: &mut Command| {
            command.current_dir(root).env("JAVA_HOME", &jdk.home);
            command.args(["-d", out, "Ann.java", "Members.java"]);
            let output = command.output().unwrap();
            let text = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{text}");
        };
        compile("javac-out", &mut Command::new(jdk.javac()));
        compile(
            "merapi-out",
            Command::new(env!("CARGO_BIN_EXE_merapi")).arg("--mode=javac"),
        );
        let expected = dump(jdk, &root.join("javac-out"));
        let actual = dump(jdk, &root.join("merapi-out"));
        assert_eq!(actual, expected, "JDK {}", jdk.version);
    }
}

#[test]
fn complex_type_annotation_paths_match_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::write(root.join("Ann.java"), ANNOTATIONS).unwrap();
    std::fs::write(root.join("P.java"), BASE).unwrap();
    let mut sources = vec!["Ann.java", "P.java"];
    if jdk.feature >= 26 {
        std::fs::write(root.join("PExtra.java"), BOTH).unwrap();
        sources.push("PExtra.java");
    }
    if jdk.feature == 27 {
        std::fs::write(root.join("PFlip27.java"), FLIP27).unwrap();
        sources.push("PFlip27.java");
    }
    if jdk.feature >= 21 {
        std::fs::write(root.join("PBlockInit.java"), BLOCKINIT).unwrap();
        sources.push("PBlockInit.java");
    }
    let compile = |out: &str, command: &mut Command| {
        command.current_dir(root).arg("-d").arg(out).args(&sources);
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    compile("javac-out", &mut Command::new(jdk.javac()));
    compile(
        "merapi-out",
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .arg("--mode=javac")
            .env("JAVA_HOME", &jdk.home),
    );
    let expected = dump(&jdk, &root.join("javac-out"));
    let actual = dump(&jdk, &root.join("merapi-out"));
    assert_eq!(actual, expected);
}

const INNER_ARRAY_LOCALS: &str = r#"import java.util.function.Consumer;
class Locals {
    class In {
        class Deep {}
        class Gen<Q> {}
    }
    static class Nested {}
    Consumer<In[]> field = (@TA In[] p) -> { @TB In[] q = p; use(q); };
    void plain() {
        @TA In a = null;
        @TA In[] b = null;
        @TA In c[] = null, d = null;
        @TA In[] @TB [] e = null;
        @TA In.Deep[][] f = null;
        In.@TA Deep[] g = null;
        @TA In.Gen<String>[] h = null;
        @TA Nested[] i = null;
        use(a, b, c, d, e, f, g, h, i);
    }
    void scoped(Object o) {
        class Own {}
        @TA Own[] a = null;
        for (@TA In[] b : new In[0][]) use(b);
        if (o instanceof @TB In[] c) use(c);
        boolean d = o instanceof @TB In[];
        Object e = (@TA In[]) o;
        use(a, d, e);
    }
    static void use(Object... all) {}
}
"#;

#[test]
fn inner_array_locals_match_every_javac() {
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        std::fs::write(root.join("Ann.java"), ANNOTATIONS).unwrap();
        std::fs::write(root.join("Locals.java"), INNER_ARRAY_LOCALS).unwrap();
        let compile = |out: &str, command: &mut Command| {
            command.current_dir(root).env("JAVA_HOME", &jdk.home);
            command.args(["-d", out, "Ann.java", "Locals.java"]);
            let output = command.output().unwrap();
            let text = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{text}");
        };
        compile("javac-out", &mut Command::new(jdk.javac()));
        compile(
            "merapi-out",
            Command::new(env!("CARGO_BIN_EXE_merapi")).arg("--mode=javac"),
        );
        let expected = dump(jdk, &root.join("javac-out"));
        let actual = dump(jdk, &root.join("merapi-out"));
        assert_eq!(actual, expected, "JDK {}", jdk.version);
    }
}
