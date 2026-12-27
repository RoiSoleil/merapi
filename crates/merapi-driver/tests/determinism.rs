use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk;

const JOBS: [&[&str]; 4] = [&["--jobs=1"], &["--jobs=2"], &["--jobs=8"], &[]];

const OUTER: &str = r#"package p;

public class Outer {
    static class Inner {
        Runnable r = () -> System.out.println("inner");

        int pick(Color c) {
            switch (c) {
                case RED: return 1;
                case GREEN: return 2;
                default: return 3;
            }
        }
    }

    Object anon = new Object() {
        public String toString() {
            return "anon";
        }
    };

    int name(Color c) {
        return switch (c) {
            case RED -> 10;
            case GREEN -> 20;
            case BLUE -> 30;
        };
    }
}
"#;

fn compile(root: &Path, sources: &[PathBuf], out: &Path, classpath: &Path) {
    compile_with(root, sources, out, classpath, &[]);
}

fn compile_with(root: &Path, sources: &[PathBuf], out: &Path, classpath: &Path, extra: &[&str]) {
    std::fs::create_dir_all(out).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    if let Some(jdk) = jdk::latest() {
        command.env("JAVA_HOME", jdk.home);
    }
    let status = command
        .current_dir(root)
        .arg("--mode=javac")
        .args(extra)
        .arg("-d")
        .arg(out)
        .arg("-cp")
        .arg(classpath)
        .args(sources)
        .status()
        .unwrap();
    assert!(status.success());
}

fn read_tree(dir: &Path, base: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_tree(&path, base, out);
        } else {
            let name = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(name, std::fs::read(&path).unwrap());
        }
    }
}

#[test]
fn output_is_identical_across_runs_and_ignores_stale_classes() {
    if jdk::latest().is_none() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: determinism test skipped");
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("src/p")).unwrap();
    let color = root.join("src/p/Color.java");
    std::fs::write(
        &color,
        "package p;\n\npublic enum Color { RED, GREEN, BLUE }\n",
    )
    .unwrap();
    let mut sources = vec![root.join("src/p/Outer.java"), color];
    std::fs::write(&sources[0], OUTER).unwrap();
    for i in 0..24 {
        let path = root.join(format!("src/p/Other{i}.java"));
        let body = OUTER.replace("class Outer", &format!("class Other{i}"));
        std::fs::write(&path, body).unwrap();
        sources.push(path);
    }
    let stale = root.join("stale");
    compile(root, &sources, &stale, &stale);
    compile(root, &sources, &stale, &stale);
    let mut first: Option<BTreeMap<String, Vec<u8>>> = None;
    for (run, extra) in JOBS.into_iter().chain([&[][..]]).enumerate() {
        let out = root.join(format!("out{run}"));
        compile_with(root, &sources, &out, &stale, extra);
        let mut files = BTreeMap::new();
        read_tree(&out, &out, &mut files);
        assert!(files.contains_key("p/Outer$1.class"));
        assert!(files.contains_key("p/Outer$2.class"));
        assert!(!files.contains_key("p/Outer$3.class"));
        match &first {
            None => first = Some(files),
            Some(f) => assert!(f == &files, "run {run} differs from run 0"),
        }
    }
}

#[test]
fn bridges_of_a_deep_source_hierarchy_do_not_depend_on_threads() {
    if jdk::latest().is_none() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: determinism test skipped");
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("src/q")).unwrap();
    let mut sources = Vec::new();
    let mut write = |name: &str, body: String| {
        let path = root.join(format!("src/q/{name}.java"));
        std::fs::write(&path, body).unwrap();
        sources.push(path);
    };
    write(
        "G",
        "package q;\n\npublic interface G<T> {\n    T get();\n    void put(T t);\n}\n".into(),
    );
    write(
        "C0",
        "package q;\n\npublic class C0 implements G<String> {\n    public String get() { return \"\"; }\n    public void put(String s) {}\n}\n".into(),
    );
    for i in 1..48 {
        let body = if i % 8 == 0 {
            format!(
                "package q;\n\npublic class C{i}<E> extends C{} {{\n    public String get() {{ return \"{i}\"; }}\n    public E with{i}(E e) {{ return e; }}\n}}\n",
                i - 1
            )
        } else if (i - 1) % 8 == 0 && i > 1 {
            format!(
                "package q;\n\npublic class C{i} extends C{}<Integer> {{\n    public Integer with{}(Integer e) {{ return e; }}\n}}\n",
                i - 1,
                i - 1
            )
        } else {
            format!(
                "package q;\n\npublic class C{i} extends C{} {{\n}}\n",
                i - 1
            )
        };
        write(&format!("C{i}"), body);
    }
    for i in 0..24 {
        write(
            &format!("L{i}"),
            format!(
                "package q;\n\npublic class L{i} extends C47 implements Comparable<L{i}> {{\n    public void put(String s) {{}}\n    public int compareTo(L{i} o) {{ return 0; }}\n}}\n"
            ),
        );
    }
    let classpath = root.join("none");
    let mut first: Option<BTreeMap<String, Vec<u8>>> = None;
    for (run, extra) in JOBS.into_iter().enumerate() {
        let out = root.join(format!("out{run}"));
        compile_with(root, &sources, &out, &classpath, extra);
        let mut files = BTreeMap::new();
        read_tree(&out, &out, &mut files);
        assert!(files.contains_key("q/C47.class"));
        assert!(files.contains_key("q/L23.class"));
        match &first {
            None => first = Some(files),
            Some(f) => assert!(
                f == &files,
                "run {run} differs from the single-threaded run"
            ),
        }
    }
}

fn classfile_lint_output(fixture: &Path, threads: &str) -> std::process::Output {
    let work = tempfile::tempdir().unwrap();
    let mut sources: Vec<PathBuf> = Vec::new();
    let mut pending = vec![fixture.join("src")];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|e| e == "java") {
                sources.push(path.strip_prefix(fixture).unwrap().to_path_buf());
            }
        }
    }
    sources.sort();
    let options = std::fs::read_to_string(fixture.join("options")).unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    if let Some(jdk) = jdk::latest() {
        command.env("JAVA_HOME", jdk.home);
    }
    let output = command
        .arg(format!("--jobs={threads}"))
        .current_dir(fixture)
        .arg("--mode=javac")
        .args(options.split_whitespace())
        .arg("-d")
        .arg(work.path())
        .args(&sources)
        .output()
        .unwrap();
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}: {output:?}",
        fixture.display()
    );
    output
}

#[test]
fn classfile_lint_order_ignores_thread_count() {
    if jdk::latest().is_none() {
        return;
    }
    let lints = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/lints");
    let mut fixtures: Vec<PathBuf> = std::fs::read_dir(&lints)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("classfile"))
                && std::fs::read_to_string(p.join("options"))
                    .is_ok_and(|o| o.contains("-Xlint:classfile"))
        })
        .collect();
    fixtures.sort();
    assert!(!fixtures.is_empty());
    for fixture in fixtures {
        let serial = classfile_lint_output(&fixture, "1");
        for threads in ["2", "8"] {
            let parallel = classfile_lint_output(&fixture, threads);
            assert_eq!(serial, parallel, "{} {threads}", fixture.display());
        }
    }
}

fn copy_with_major(from: &Path, to: &Path, major: u16) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_with_major(&path, &target, major);
        } else {
            let mut bytes = std::fs::read(&path).unwrap();
            if path.extension().is_some_and(|e| e == "class") {
                bytes[6..8].copy_from_slice(&major.to_be_bytes());
            }
            std::fs::write(target, bytes).unwrap();
        }
    }
}

#[test]
fn newer_class_file_order_ignores_thread_count() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let errors = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/errors");
    for name in [
        "class-file-version-newer-order",
        "class-file-version-newer",
        "class-file-version-newer-transitive",
        "class-file-version-newer-shared",
    ] {
        for lint in ["", " -Xlint:classfile"] {
            let work = tempfile::tempdir().unwrap();
            copy_with_major(&errors.join(name), work.path(), jdk.feature as u16 + 45);
            let options = std::fs::read_to_string(work.path().join("options")).unwrap();
            std::fs::write(
                work.path().join("options"),
                format!("{}{lint}", options.trim()),
            )
            .unwrap();
            let serial = classfile_lint_output(work.path(), "1");
            let stderr = String::from_utf8_lossy(&serial.stderr);
            assert!(stderr.contains("is newer than"), "{name}{lint}: {stderr}");
            for threads in ["2", "8"] {
                let parallel = classfile_lint_output(work.path(), threads);
                assert_eq!(serial, parallel, "{name}{lint} {threads}");
            }
        }
    }
}

#[test]
fn newer_class_file_order_is_stable_across_parallel_runs() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let errors = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/errors");
    for name in [
        "class-file-version-newer-transitive",
        "class-file-version-newer-shared",
    ] {
        let work = tempfile::tempdir().unwrap();
        copy_with_major(&errors.join(name), work.path(), jdk.feature as u16 + 45);
        let serial = classfile_lint_output(work.path(), "1");
        for run in 0..20 {
            let parallel = classfile_lint_output(work.path(), "8");
            assert_eq!(serial, parallel, "{name} run {run}");
        }
    }
}

#[test]
fn local_class_cycle_diagnostics_ignore_thread_count() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let lib = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/errors/bad-class-file-supertype-cycle/lib");
    let work = tempfile::tempdir().unwrap();
    std::fs::write(
        work.path().join("M.java"),
        r#"class M {
    void f() {
        class L1 extends pc.A { }
        class L2 implements pc.A.I { }
    }
    void g() {
        class L3 extends pc.A { }
    }
}
class N { void h() { class L4 implements pc.A.I { } } }
"#,
    )
    .unwrap();
    let mut outputs = Vec::new();
    for jobs in ["1", "2", "8"] {
        let out = work.path().join(format!("out{jobs}"));
        std::fs::create_dir_all(&out).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-XDrawDiagnostics"])
            .arg(format!("--jobs={jobs}"))
            .arg("-cp")
            .arg(&lib)
            .arg("-d")
            .arg(&out)
            .arg("M.java")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        outputs.push(output);
    }
    let stderr = String::from_utf8_lossy(&outputs[0].stderr);
    assert!(stderr.contains("cyclic.inheritance"), "{stderr}");
    assert_eq!(outputs[0], outputs[1]);
    assert_eq!(outputs[0], outputs[2]);
}

#[test]
fn anonymous_and_local_cycle_sites_across_files_ignore_thread_count() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let lib = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/errors/bad-class-file-anon-supertype-cycle/lib");
    let work = tempfile::tempdir().unwrap();
    std::fs::write(
        work.path().join("A1.java"),
        "class A1 { void m() { class L implements pc.A.I {} } Object o = new pc.A.I() {}; }\n",
    )
    .unwrap();
    std::fs::write(
        work.path().join("B1.java"),
        "class B1 { Object o = new pc.A.I() {}; void m() { class L implements pc.A.I {} } }\n",
    )
    .unwrap();
    let mut outputs = Vec::new();
    for jobs in ["1", "2", "8", "1", "2", "8"] {
        let out = work.path().join(format!("out{jobs}"));
        std::fs::create_dir_all(&out).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-XDrawDiagnostics"])
            .arg(format!("--jobs={jobs}"))
            .arg("-cp")
            .arg(&lib)
            .arg("-d")
            .arg(&out)
            .args(["A1.java", "B1.java"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        outputs.push(output);
    }
    let stderr = String::from_utf8_lossy(&outputs[0].stderr);
    let stderr = merapi_diag::without_line_separator(&stderr, merapi_diag::LINE_SEPARATOR);
    assert!(
        stderr.starts_with("A1.java:1:46: compiler.err.cyclic.inheritance: pc.A.I\n"),
        "{stderr}"
    );
    for output in &outputs[1..] {
        assert_eq!(&outputs[0], output);
    }
}

#[test]
fn enclosing_method_checks_against_busy_source_classes_ignore_thread_count() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let lib = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/errors/bad-class-file-enclosing-method-prefix/lib");
    let work = tempfile::tempdir().unwrap();
    let mut files = vec![
        (
            "Src.java".to_string(),
            "package pc;\npublic class Src extends Base { void m() {} }\n".to_string(),
        ),
        (
            "Base.java".to_string(),
            "package pc;\npublic class Base extends Base2 {}\n".to_string(),
        ),
        (
            "Base2.java".to_string(),
            "package pc;\npublic class Base2 {}\n".to_string(),
        ),
    ];
    for i in 1..=16 {
        files.push((
            format!("U{i}.java"),
            format!(
                "package pc;\nclass U{i} extends Host$1L {{ static class N extends Src {{}} }}\n"
            ),
        ));
    }
    files.sort();
    for (name, text) in &files {
        std::fs::write(work.path().join(name), text).unwrap();
    }
    let mut outputs = Vec::new();
    for jobs in ["1", "2", "8", "1", "2", "8"] {
        let out = work.path().join(format!("out{jobs}"));
        std::fs::create_dir_all(&out).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-XDrawDiagnostics"])
            .arg(format!("--jobs={jobs}"))
            .arg("-cp")
            .arg(&lib)
            .arg("-d")
            .arg(&out)
            .args(files.iter().map(|(name, _)| name))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        outputs.push(output);
    }
    let stderr = String::from_utf8_lossy(&outputs[0].stderr);
    let stderr = merapi_diag::without_line_separator(&stderr, merapi_diag::LINE_SEPARATOR);
    assert!(
        stderr.starts_with(
            "U1.java:2:18: compiler.err.cant.access: pc.Host$1L, (compiler.misc.bad.class.file.header: Host$1L.class, (compiler.misc.bad.enclosing.method: pc.Host$1L))\n\
U10.java:2:19: compiler.err.cant.resolve: kindname.class, Host$1L, , \n"
        ),
        "{stderr}"
    );
    for output in &outputs[1..] {
        assert_eq!(&outputs[0], output);
    }
}

#[test]
fn newer_param_class_file_order_is_stable_across_parallel_runs() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    fn copy_lib(from: &Path, to: &Path, major: u16) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let path = entry.unwrap().path();
            let target = to.join(path.file_name().unwrap());
            if path.is_dir() {
                copy_lib(&path, &target, major);
            } else {
                let mut bytes = std::fs::read(&path).unwrap();
                if path.file_name().is_some_and(|name| name == "H.class") {
                    bytes[6..8].copy_from_slice(&major.to_be_bytes());
                }
                std::fs::write(target, bytes).unwrap();
            }
        }
    }
    let lib_src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/errors/class-file-version-newer-transitive/lib");
    let work = tempfile::tempdir().unwrap();
    let lib = work.path().join("lib");
    copy_lib(&lib_src, &lib, jdk.feature as u16 + 45);
    let mut sources = Vec::new();
    for name in ["A", "B", "C", "D", "E", "F", "G", "H"] {
        let source = work.path().join(format!("{name}.java"));
        std::fs::write(
            &source,
            format!(
                "class {name} {{\n    void m() {{\n        pc.F.h(null);\n        int x = \"s\";\n    }}\n}}\n"
            ),
        )
        .unwrap();
        sources.push(source);
    }
    let run = |jobs: &str, run: usize| {
        let out = work.path().join(format!("out{jobs}-{run}"));
        std::fs::create_dir_all(&out).unwrap();
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-XDrawDiagnostics"])
            .arg(format!("--jobs={jobs}"))
            .arg("-cp")
            .arg(&lib)
            .arg("-d")
            .arg(&out)
            .args(&sources)
            .output()
            .unwrap()
    };
    let serial = run("1", 0);
    assert_eq!(serial.status.code(), Some(1), "{serial:?}");
    let stderr = String::from_utf8_lossy(&serial.stderr);
    assert!(stderr.contains("big.major.version"), "{stderr}");
    assert_eq!(serial, run("2", 0));
    for index in 0..20 {
        assert_eq!(serial, run("8", index), "run {index}");
    }
}

#[test]
fn once_per_compilation_errors_do_not_depend_on_threads() {
    if jdk::latest().is_none() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: determinism test skipped");
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("src/r")).unwrap();
    let mut sources = Vec::new();
    for i in 0..32 {
        let path = root.join(format!("src/r/T{i}.java"));
        std::fs::write(
            &path,
            format!(
                "package r;\n\nimport java.util.*;\n\nclass T{i} {{\n    boolean m(Object o, List<String> l, Set<String> s) {{\n        return o instanceof ArrayList<String> || l instanceof ArrayList<String> || s instanceof ArrayList<Integer>;\n    }}\n}}\n"
            ),
        )
        .unwrap();
        sources.push(path);
    }
    let mut first = None;
    for (run, extra) in JOBS.into_iter().enumerate() {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        if let Some(jdk) = jdk::latest() {
            command.env("JAVA_HOME", jdk.home);
        }
        let output = command
            .current_dir(root)
            .args(extra)
            .args([
                "--mode=javac",
                "-XDrawDiagnostics",
                "--release",
                "15",
                "-d",
                "none",
            ])
            .args(&sources)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            stderr.matches("reifiable.types.instanceof").count(),
            1,
            "{stderr}"
        );
        match &first {
            None => first = Some(output),
            Some(f) => assert_eq!(f, &output, "run {run} differs from the single-threaded run"),
        }
    }
}

#[test]
fn newer_class_files_behind_model_caches_ignore_thread_count() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let lib_src = work.path().join("libsrc/q");
    std::fs::create_dir_all(&lib_src).unwrap();
    let lib_sources = [
        (
            "Outer",
            "package q;\npublic class Outer<T> {\n    public class In<U> {\n        public U u;\n        public T t() { return null; }\n    }\n}\n",
        ),
        (
            "Base",
            "package q;\npublic class Base<T> {\n    public T get() { return null; }\n    public void bm() {}\n}\n",
        ),
        (
            "Mid",
            "package q;\npublic class Mid extends Base<String> {}\n",
        ),
        (
            "Iface",
            "package q;\npublic interface Iface {\n    default void im() {}\n}\n",
        ),
        (
            "Impl",
            "package q;\npublic class Impl implements Iface {}\n",
        ),
    ];
    let mut lib_files = Vec::new();
    for (name, text) in lib_sources {
        let path = lib_src.join(format!("{name}.java"));
        std::fs::write(&path, text).unwrap();
        lib_files.push(path);
    }
    let lib = work.path().join("lib");
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&lib)
        .args(&lib_files)
        .status()
        .unwrap();
    assert!(status.success());
    for name in ["Outer", "Base", "Iface"] {
        let path = lib.join(format!("q/{name}.class"));
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[6..8].copy_from_slice(&(jdk.feature as u16 + 45).to_be_bytes());
        std::fs::write(&path, bytes).unwrap();
    }
    let sources = [
        (
            "A",
            "class A {\n    q.Outer<String>.In<Integer> f;\n    void m() { int x = \"s\"; }\n}\n",
        ),
        (
            "B",
            "class B extends q.Mid {\n    void m() { bm(); int x = \"s\"; }\n}\n",
        ),
        (
            "C",
            "class C extends q.Impl {\n    void m() { im(); int x = \"s\"; }\n}\n",
        ),
        (
            "D",
            "class D {\n    void m(q.Outer<String>.In<Integer> i) { Integer k = i.u; int x = \"s\"; }\n}\n",
        ),
        (
            "E",
            "class E {\n    void m() { String s = new q.Mid().get(); int x = \"s\"; }\n}\n",
        ),
        (
            "F",
            "class F {\n    q.Outer<String>.In<Integer> g() { return null; }\n    void m() { int x = \"s\"; }\n}\n",
        ),
    ];
    let mut files = Vec::new();
    for (name, text) in sources {
        let path = work.path().join(format!("{name}.java"));
        std::fs::write(&path, text).unwrap();
        files.push(path);
    }
    let run = |lint: &[&str], jobs: &str, index: usize| {
        let out = work.path().join(format!("out-{jobs}-{index}"));
        std::fs::create_dir_all(&out).unwrap();
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-XDrawDiagnostics"])
            .args(lint)
            .arg(format!("--jobs={jobs}"))
            .arg("-cp")
            .arg(&lib)
            .arg("-d")
            .arg(&out)
            .args(&files)
            .output()
            .unwrap()
    };
    for lint in [&[][..], &["-Xlint:classfile"][..]] {
        let serial = run(lint, "1", 0);
        assert_eq!(serial.status.code(), Some(1), "{serial:?}");
        let stderr = String::from_utf8_lossy(&serial.stderr);
        for name in ["Outer", "Base", "Iface"] {
            assert!(
                stderr.contains(&format!("big.major.version: {name}.class")),
                "{lint:?} {name}: {stderr}"
            );
        }
        assert_eq!(serial, run(lint, "2", 0), "{lint:?}");
        for index in 0..20 {
            assert_eq!(serial, run(lint, "8", index), "{lint:?} run {index}");
        }
    }
}

#[test]
fn class_names_reused_as_member_names_ignore_thread_count() {
    let Some(jdk) = jdk::latest() else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let count = 40;
    for variant in ["valid", "clash", "duplicate"] {
        let dir = work.path().join(variant);
        std::fs::create_dir_all(dir.join("p")).unwrap();
        let mut files = Vec::new();
        for i in 0..count {
            let next = (i + 1) % count;
            let prev = (i + count - 1) % count;
            let mut text = format!(
                "package p;\n\nclass C{i} {{\n    int C{next};\n    C{prev} C{prev}() {{ return null; }}\n    void C{next}(C{next} C{next}) {{ C{next}.C{i}(); }}\n    Object o = new Object() {{}};\n    Object m() {{ class C{next}L {{}} return new C{next}L(); }}\n    interface C{prev}I {{ void C{i}(); }}\n"
            );
            if variant == "clash" {
                text.push_str(&format!(
                    "    void clash(java.util.List<String> C{next}) {{}}\n    void clash(java.util.List<Integer> C{prev}) {{}}\n"
                ));
            }
            text.push_str("}\n");
            if variant == "duplicate" {
                text.push_str(&format!("\nclass D{} {{}}\n", i % 5));
            }
            let path = dir.join(format!("p/C{i}.java"));
            std::fs::write(&path, text).unwrap();
            files.push(path);
        }
        let run = |jobs: &str, index: usize| {
            let out = dir.join(format!("out-{jobs}-{index}"));
            std::fs::create_dir_all(&out).unwrap();
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(&dir)
                .env("JAVA_HOME", &jdk.home)
                .args(["--mode=javac", "-XDrawDiagnostics"])
                .arg(format!("--jobs={jobs}"))
                .arg("-d")
                .arg(&out)
                .args(&files)
                .output()
                .unwrap();
            let mut classes = BTreeMap::new();
            read_tree(&out, &out, &mut classes);
            std::fs::remove_dir_all(&out).unwrap();
            (output, classes)
        };
        let (serial, serial_classes) = run("1", 0);
        let stderr = String::from_utf8_lossy(&serial.stderr);
        match variant {
            "valid" => {
                assert!(serial.status.success(), "{stderr}");
                assert_eq!(
                    serial_classes.len(),
                    count * 4,
                    "{:?}",
                    serial_classes.keys()
                );
            }
            "clash" => assert!(stderr.contains("clash(java.util.List"), "{stderr}"),
            _ => assert!(stderr.contains("duplicate.class"), "{stderr}"),
        }
        for jobs in ["2", "8"] {
            for index in 0..20 {
                let (output, classes) = run(jobs, index);
                assert_eq!(serial, output, "{jobs} run {index}");
                assert!(serial_classes == classes, "{jobs} run {index}");
            }
        }
    }
}

#[test]
fn ecj_superinterface_collisions_do_not_depend_on_threads() {
    if jdk::latest().is_none() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: determinism test skipped");
        return;
    }
    for newer in [false, true] {
        ecj_superinterface_collisions_run(newer);
    }
}

fn ecj_superinterface_collisions_run(newer: bool) {
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("src/c")).unwrap();
    let mut sources = Vec::new();
    let base = root.join("src/c/I.java");
    std::fs::write(
        &base,
        "package c;\n\npublic interface I<T> {\n    void m(T t);\n}\n\ninterface J extends I<Integer> {\n}\n",
    )
    .unwrap();
    sources.push(base);
    for i in 0..24 {
        let path = root.join(format!("src/c/C{i}.java"));
        let field = if newer { "pc.S s;" } else { "" };
        std::fs::write(
            &path,
            format!(
                "package c;\n\nabstract class C{i} implements I<String>, J {{\n}}\n\nabstract class D{i} extends C{i} implements I<String> {{\n    public void m(String s) {{\n    }}\n    {field}\n}}\n"
            ),
        )
        .unwrap();
        sources.push(path);
    }
    let lib = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/errors/class-file-version-newer-order/lib");
    let run = |jobs: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        if let Some(jdk) = jdk::latest() {
            command.env("JAVA_HOME", jdk.home);
        }
        command
            .current_dir(root)
            .arg(format!("--jobs={jobs}"))
            .args(["--mode=ecj", "--release", "21", "-d", "none"])
            .args(if newer {
                vec!["-cp".to_string(), lib.display().to_string()]
            } else {
                Vec::new()
            })
            .args(&sources)
            .output()
            .unwrap()
    };
    let serial = run("1");
    assert!(!serial.status.success(), "{serial:?}");
    assert!(
        String::from_utf8_lossy(&serial.stderr)
            .contains("cannot be implemented more than once with different arguments"),
        "{serial:?}"
    );
    for index in 0..20 {
        for jobs in ["2", "8"] {
            assert_eq!(
                serial,
                run(jobs),
                "run {index} with {jobs} threads, newer {newer}"
            );
        }
    }
}

#[test]
fn ecj_missing_enclosing_classes_do_not_depend_on_threads() {
    if jdk::latest().is_none() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: determinism test skipped");
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("lib/pc")).unwrap();
    std::fs::create_dir_all(root.join("lib/pq")).unwrap();
    std::fs::create_dir_all(root.join("src")).unwrap();
    let outer = root.join("lib/pc/Outer.java");
    let other = root.join("lib/pq/Other.java");
    std::fs::write(
        &outer,
        "package pc;\npublic class Outer { public static class Pub {} }\n",
    )
    .unwrap();
    std::fs::write(
        &other,
        "package pq;\npublic class Other { public static class X {} }\n",
    )
    .unwrap();
    let classes = root.join("classes");
    compile(root, &[outer, other], &classes, &classes);
    std::fs::remove_file(classes.join("pc/Outer.class")).unwrap();
    std::fs::remove_file(classes.join("pq/Other.class")).unwrap();
    let mut sources = Vec::new();
    for i in 0..16 {
        let path = root.join(format!("src/R{i}.java"));
        std::fs::write(
            &path,
            format!(
                "class R{i} {{\n    pq.Other$X b;\n    pc.Outer$Pub a;\n    void m() {{ pc.Outer$Pub c; pq.Other$X d; }}\n}}\n"
            ),
        )
        .unwrap();
        sources.push(path);
    }
    let mut first = None;
    for extra in JOBS {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        if let Some(jdk) = jdk::latest() {
            command.env("JAVA_HOME", jdk.home);
        }
        let output = command
            .current_dir(root)
            .args(extra)
            .args(["--mode=ecj", "-21", "-d", "none", "-cp"])
            .arg(&classes)
            .args(&sources)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(
            stderr
                .matches("It is indirectly referenced from required .class files")
                .count(),
            2,
            "{stderr}"
        );
        assert!(
            stderr.find("type pc.Outer cannot") < stderr.find("type pq.Other cannot"),
            "{stderr}"
        );
        match &first {
            None => first = Some(stderr),
            Some(f) => assert_eq!(f, &stderr, "{extra:?}"),
        }
    }
}

#[test]
fn javac_missing_enclosing_classes_do_not_depend_on_threads() {
    if jdk::latest().is_none() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: determinism test skipped");
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    std::fs::create_dir_all(root.join("lib/pc")).unwrap();
    std::fs::create_dir_all(root.join("sp/pc")).unwrap();
    std::fs::create_dir_all(root.join("src/pc")).unwrap();
    let a = root.join("lib/pc/A.java");
    let outer = root.join("lib/pc/Outer.java");
    let q = root.join("lib/pc/Q.java");
    std::fs::write(
        &q,
        "package pc;\npublic class Q { public static class In {} }\n",
    )
    .unwrap();
    std::fs::write(
        &a,
        "package pc;\npublic class A { public static class B { public static class C {} } }\n",
    )
    .unwrap();
    std::fs::write(
        &outer,
        "package pc;\npublic class Outer { public static class Pub {} public static class Q {} }\n",
    )
    .unwrap();
    let classes = root.join("classes");
    compile(root, &[a, outer, q], &classes, &classes);
    for name in ["A", "A$B", "Outer", "Q"] {
        std::fs::remove_file(classes.join(format!("pc/{name}.class"))).unwrap();
    }
    std::fs::write(
        root.join("sp/pc/A.java"),
        "package pc;\npublic class A {}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("sp/pc/Q.java"),
        "package pc;\npublic class Q { public static class In {} }\n",
    )
    .unwrap();
    let mut sources = Vec::new();
    for i in 0..16 {
        let path = root.join(format!("src/pc/R{i}.java"));
        let base = ["A$B$C", "Outer$Pub", "Outer$Q"][i % 3];
        std::fs::write(
            &path,
            format!(
                "package pc;\nclass R{i} {{\n    Object q = new Q$In() {{}};\n    Object a = new {base}() {{}};\n    Object b = new Outer$Q() {{}};\n    Object c = new A$B$C() {{}};\n}}\n"
            ),
        )
        .unwrap();
        sources.push(path);
    }
    let mut first = None;
    for extra in JOBS {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        if let Some(jdk) = jdk::latest() {
            command.env("JAVA_HOME", jdk.home);
        }
        let output = command
            .current_dir(root)
            .args(extra)
            .args(["--mode=javac", "-XDrawDiagnostics", "-d"])
            .arg(root.join("out"))
            .arg("-cp")
            .arg(&classes)
            .arg("-sourcepath")
            .arg(root.join("sp"))
            .args(&sources)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(
            stderr
                .matches("compiler.misc.class.file.not.found: pc.Outer)")
                .count(),
            1,
            "{stderr}"
        );
        assert_eq!(
            stderr
                .matches("compiler.misc.class.file.not.found: pc.A$B)")
                .count(),
            1,
            "{stderr}"
        );
        assert!(!stderr.contains("pc.Q"), "{stderr}");
        match &first {
            None => first = Some(stderr),
            Some(f) => assert_eq!(f, &stderr, "{extra:?}"),
        }
    }
    let valid: Vec<PathBuf> = (0..8)
        .map(|i| {
            let path = root.join(format!("src/pc/V{i}.java"));
            std::fs::write(
                &path,
                format!("package pc;\nclass V{i} {{\n    Object q = new Q.In();\n}}\n"),
            )
            .unwrap();
            path
        })
        .collect();
    let mut first_tree = None;
    for (run, extra) in JOBS.into_iter().enumerate() {
        let out = root.join(format!("valid{run}"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        if let Some(jdk) = jdk::latest() {
            command.env("JAVA_HOME", jdk.home);
        }
        let output = command
            .current_dir(root)
            .args(extra)
            .args(["--mode=javac", "-d"])
            .arg(&out)
            .arg("-cp")
            .arg(&classes)
            .arg("-sourcepath")
            .arg(root.join("sp"))
            .args(&valid)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let mut tree = BTreeMap::new();
        read_tree(&out, &out, &mut tree);
        assert!(tree.contains_key("pc/Q.class"), "{:?}", tree.keys());
        match &first_tree {
            None => first_tree = Some(tree),
            Some(f) => assert!(f == &tree, "{extra:?}"),
        }
    }
}

#[test]
fn ecj_type_names_do_not_depend_on_the_completion_order() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: determinism test skipped");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let sources = [
        (
            "First.java",
            "class First implements Comparable<First> {\n    public int compareTo(First o) { return 0; }\n}\n",
        ),
        (
            "Second.java",
            "class Second {\n    static class Base { static class Out {} }\n    Object m() {\n        return new Base() {\n            class In extends Out {\n                void twice() {}\n                void twice() {}\n            }\n        };\n    }\n}\n",
        ),
        (
            "Third.java",
            "class Third {\n    static class D {\n        C<String> f;\n        static class C<F extends A<D>> {}\n    }\n    static final class A<T> {}\n}\n",
        ),
    ];
    for (name, text) in sources {
        std::fs::write(root.join(name), text).unwrap();
    }
    for extra in JOBS {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .env("JAVA_HOME", &jdk.home)
            .current_dir(root)
            .args(extra)
            .args(["--mode=ecj", "-21", "-d", "none"])
            .args(sources.map(|(name, _)| name))
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            stderr
                .matches("Duplicate method twice() in type new Second.Base(){}.In")
                .count(),
            2,
            "{extra:?} {stderr}"
        );
        assert!(
            stderr.contains("bounded by the final type Third.A<Third.D>."),
            "{extra:?} {stderr}"
        );
    }
}

#[test]
fn casts_of_specialized_enums_ignore_thread_count_and_file_order() {
    let Some(jdk) = jdk::latest().filter(|jdk| jdk.feature >= 21) else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let mut files = Vec::new();
    for i in 0..24 {
        let name = format!("Enum{i}.java");
        let text = format!("interface K{i} {{ }} enum En{i} {{ A {{ }}, B }}\n");
        std::fs::write(work.path().join(&name), text).unwrap();
        files.push(name);
        let cast = match i % 4 {
            0 => format!("Object m(En{i} v) {{ return (K{i}) v; }}"),
            1 => format!("boolean m(En{i} v) {{ return v instanceof K{i}; }}"),
            2 => format!("Object m(K{i}[] v) {{ return (En{i}[]) v; }}"),
            _ => format!("boolean m(En{i} v, K{i} w) {{ return v == w; }}"),
        };
        let name = format!("Use{i}.java");
        let text = format!("class Use{i} {{ {cast} }}\n");
        std::fs::write(work.path().join(&name), text).unwrap();
        files.push(name);
    }
    for order in 0..3 {
        match order {
            1 => files.reverse(),
            2 => files.sort(),
            _ => {}
        }
        for jobs in ["1", "4", "16", "16"] {
            let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                .current_dir(work.path())
                .env("JAVA_HOME", &jdk.home)
                .args(["--mode=javac", "-XDrawDiagnostics", "-d", "out"])
                .arg(format!("--jobs={jobs}"))
                .args(&files)
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(1), "{output:?}");
            let stderr = String::from_utf8_lossy(&output.stderr);
            for i in 0..24 {
                let file = format!("Use{i}.java:1:");
                let errors = stderr.lines().filter(|line| line.starts_with(&file));
                assert_eq!(errors.count(), 1, "{file} {jobs} {order}: {stderr}");
            }
        }
    }
}

#[test]
fn array_casts_of_specialized_enums_follow_the_jdk() {
    let source =
        "interface K { } enum En { A { }, B } class X { Object m(En[] v) { return (K[]) v; } }\n";
    for jdk in jdk::discover() {
        if jdk.feature < 17 {
            continue;
        }
        let work = tempfile::tempdir().unwrap();
        std::fs::write(work.path().join("X.java"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(work.path())
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-d", "out", "X.java"])
            .output()
            .unwrap();
        assert_eq!(output.status.success(), jdk.feature < 21, "{output:?}");
    }
}

#[test]
fn first_reads_behind_type_caches_ignore_thread_count_and_file_size() {
    let shapes = [
        "Make.a0(Make.a3());",
        "boolean r = Make.b3() == null; Make.b0(Make.b3());",
        "var r = o == null ? Make.d3() : Make.d2(); r.toString();",
        "Make.f(x -> x);",
        "Object r = Make.e3().getClass();",
        "int r = S.C;",
    ];
    let mut library = vec![(
        "Missing".to_string(),
        "public @interface Missing { int x() default 0; }".to_string(),
    )];
    let mut makers = String::from("public static void f(F2<String> f) { } ");
    for kind in ["A", "B", "D", "E"] {
        let name = kind.to_lowercase();
        for i in 0..4 {
            let sup = match i {
                0 => String::new(),
                _ => format!(" extends {kind}{}<T>", i - 1),
            };
            library.push((
                format!("{kind}{i}"),
                format!("@Missing(x = {i}) @N.Tag(x = {i}) public class {kind}{i}<T>{sup} {{ }}"),
            ));
        }
        makers.push_str(&format!(
            "public static {kind}3<String> {name}3() {{ return null; }}
             public static {kind}2<Integer> {name}2() {{ return null; }}
             public static void {name}0({kind}0<String> v) {{ }}\n"
        ));
    }
    let interfaces = [
        ("F0", "F0<T> { T f(T t); }"),
        ("F1", "F1<T> extends F0<T> { }"),
        ("F2", "F2<T> extends F1<T> { }"),
    ];
    for (name, text) in interfaces {
        library.push((
            name.into(),
            format!("@Missing(x = 1) public interface {text}"),
        ));
    }
    let constant = "@Missing(x = 1) public class K { public static final int V = 3; }";
    library.push(("K".into(), constant.into()));
    let nested = "@Missing(x = 1) public class N { public @interface Tag { int x(); } }";
    library.push(("N".into(), nested.into()));
    library.push(("Make".into(), format!("public class Make {{ {makers} }}")));
    let jdks = jdk::discover();
    let jdks = jdks.iter().filter(|jdk| (17..27).contains(&jdk.feature));
    for (jdk, roots_only) in jdks.flat_map(|jdk| [(jdk, false), (jdk, true)]) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        let mut javac = Command::new(jdk.javac());
        javac.current_dir(root).args(["-d", "lib"]);
        for (name, text) in &library {
            let file = format!("{name}.java");
            let marked = !roots_only || name.ends_with('0') || ["K", "N"].contains(&name.as_str());
            let text = match text.strip_prefix("@Missing") {
                Some(plain) if !marked => plain.split_once(')').unwrap().1,
                _ => text,
            };
            std::fs::write(root.join(&file), text).unwrap();
            javac.arg(file);
        }
        assert!(javac.status().unwrap().success());
        std::fs::remove_file(root.join("lib/Missing.class")).unwrap();
        let constant =
            "class S { java.util.Map a; static final int C = K.V + 1; java.util.Map b; }";
        std::fs::write(root.join("S.java"), constant).unwrap();
        for shape in shapes {
            let mut expected: Option<String> = None;
            for (large, jobs) in [(0, "1"), (1, "1"), (3, "1"), (0, "16"), (1, "4"), (3, "16")] {
                for unit in 0..4 {
                    let padding = match unit == large {
                        true => " ".repeat(4000),
                        false => String::new(),
                    };
                    let text = format!(
                        "class U{unit} {{ java.util.List a; void m(Object o) {{ {shape} }} java.util.Set b; }}\n/*{padding}*/\n"
                    );
                    std::fs::write(root.join(format!("U{unit}.java")), text).unwrap();
                }
                let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
                    .current_dir(root)
                    .env("JAVA_HOME", &jdk.home)
                    .args(["--mode=javac", "-Xlint:all", "-XDrawDiagnostics"])
                    .args(["-cp", "lib", "-d", "out"])
                    .arg(format!("--jobs={jobs}"))
                    .args(["U0.java", "U1.java", "U2.java", "U3.java", "S.java"])
                    .output()
                    .unwrap();
                let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
                assert!(output.status.success(), "{shape} {stderr}");
                assert!(stderr.contains("annotation.method.not.found"), "{stderr}");
                let expected = expected.get_or_insert_with(|| stderr.clone());
                assert_eq!(&stderr, expected, "{shape} {} {large} {jobs}", jdk.feature);
            }
        }
    }
}

fn compile_library(jdk: &jdk::Jdk, root: &Path, library: &[(&str, &str)]) {
    let mut javac = Command::new(jdk.javac());
    javac
        .current_dir(root)
        .args(["-proc:none", "-nowarn", "-d", "lib"]);
    std::fs::create_dir_all(root.join("l")).unwrap();
    for (name, text) in library {
        let file = format!("l/{name}.java");
        std::fs::write(root.join(&file), text).unwrap();
        javac.arg(file);
    }
    assert!(javac.status().unwrap().success());
}

fn compare_reads(jdk: &jdk::Jdk, root: &Path, sources: &[(&str, &str)], runs: usize) {
    compare_reads_with(jdk, root, &[], sources, runs);
}

fn compare_reads_with(
    jdk: &jdk::Jdk,
    root: &Path,
    extra: &[&str],
    sources: &[(&str, &str)],
    runs: usize,
) {
    let mut args = vec!["-Xlint:all", "-XDrawDiagnostics", "-cp", "lib", "-d", "out"];
    args.extend(extra);
    for (file, text) in sources {
        std::fs::write(root.join(file), text).unwrap();
        args.push(file);
    }
    let shown = |output: std::process::Output| {
        let text = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
        (output.status.success(), text)
    };
    let clean = || {
        let _ = std::fs::remove_dir_all(root.join("out"));
    };
    clean();
    let mut javac = Command::new(jdk.javac());
    let expected = shown(javac.current_dir(root).args(&args).output().unwrap());
    for run in 0..runs {
        let jobs = ["--jobs=1", "--jobs=16", "--jobs=4"][run % 3];
        clean();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", jobs])
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(shown(output), expected, "{} {jobs} {run}", jdk.feature);
    }
}

#[test]
fn sources_cited_by_class_files_are_requested_by_their_first_read() {
    let library = [
        (
            "An",
            "package l; public @interface An { int x() default 0; }",
        ),
        ("I", "package l; @An(x = 1) public interface I<T> { }"),
        ("P", "package l; public class P<T> { }"),
        (
            "C",
            "package l; public class C<T> extends P<T> implements I<T> { public P<T> f; }",
        ),
    ];
    let broken = "package l; @Absent public @interface An { int x() default 0; }";
    let probed = "class U { void m() { l.C<String> v = null; Object o = v.f; } }";
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        compile_library(jdk, root, &library);
        std::fs::remove_file(root.join("lib/l/An.class")).unwrap();
        std::fs::write(root.join("lib/l/An.java"), broken).unwrap();
        compare_reads(jdk, root, &[("U.java", probed)], 2);
        let read = "class U { l.I<String> i; }";
        std::fs::write(root.join("U.java"), read).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-Xlint:all", "-cp", "lib", "-d", "out"])
            .arg("U.java")
            .output()
            .unwrap();
        assert!(!output.status.success(), "{} {output:?}", jdk.feature);
    }
}

#[test]
fn recursive_captures_end_while_the_class_file_reads_are_tracked() {
    let library = [
        ("A", "package l; public @interface A { int x(); }"),
        ("D", "package l; @A(x = 1) public class D { }"),
        ("Pp", "package l; public interface Pp<P extends Pp<P>> { }"),
        (
            "Mc",
            "package l; public interface Mc<P extends Pp<P>> { String get(Class<?> c); String get(P p); }",
        ),
    ];
    let unit = "class U { void m(l.D d, l.Mc<?> a, l.Mc<? extends l.Pp<?>> b) { d.hashCode(); a.get(String.class); b.get(String.class); } }";
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        compile_library(jdk, root, &library);
        std::fs::remove_file(root.join("lib/l/A.class")).unwrap();
        compare_reads(jdk, root, &[("U.java", unit)], 2);
    }
}

#[test]
fn missing_enum_constants_name_the_class_file_read_last() {
    let library = [
        ("E", "package l; public enum E { P, Q }"),
        ("A", "package l; public @interface A { E e(); }"),
        ("Clean", "package l; @A(e = E.P) public class Clean { }"),
        ("Dirty", "package l; @A(e = E.Q) public class Dirty { }"),
    ];
    let first = "class U0 { void m() { l.Dirty a = null; Object o = a; } }";
    let second = "class U1 { void m() { l.Clean a = null; Object o = a; } }";
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 17) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        compile_library(jdk, root, &library);
        compile_library(jdk, root, &[("E", "package l; public enum E { P }")]);
        compare_reads(jdk, root, &[("U0.java", first), ("U1.java", second)], 6);
        let swapped = [
            ("U0.java", second.replace("U1", "U0")),
            ("U1.java", first.replace("U0", "U1")),
        ];
        let swapped = swapped
            .each_ref()
            .map(|(file, text)| (*file, text.as_str()));
        compare_reads(jdk, root, &swapped, 6);
    }
}

#[test]
fn analyses_repeated_after_annotation_processing_keep_their_warnings() {
    let processor = r#"package l;
import java.io.*;
import java.util.*;
import javax.annotation.processing.*;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.TypeElement;
@SupportedAnnotationTypes("*")
public class Proc extends AbstractProcessor {
    int round;
    public SourceVersion getSupportedSourceVersion() { return SourceVersion.latest(); }
    public boolean process(Set<? extends TypeElement> types, RoundEnvironment env) {
        if (++round > 2) return false;
        try (Writer w = processingEnv.getFiler().createSourceFile("p.G" + round).openWriter()) {
            w.write("package p; class G" + round + " { }");
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        return false;
    }
}
"#;
    let library = [
        ("E", "package l; public enum E { P, Q }"),
        ("A", "package l; public @interface A { E e(); }"),
        ("Clean", "package l; @A(e = E.P) public class Clean { }"),
        ("Dirty", "package l; @A(e = E.Q) public class Dirty { }"),
        (
            "Old",
            "package l; @Deprecated(forRemoval = true) public class Old { public interface I { } }",
        ),
        ("Proc", processor),
    ];
    let first = "package p; class U0 { void m() { l.Dirty a = null; Object o = a; } }";
    let second = "package p; class U1 { void m() { l.Clean a = null; Object o = a; } }";
    let header = "package p; class H extends l.Old implements l.Old.I { l.Old f; l.Old g(l.Old p) { return p; } }";
    let sources = [("U0.java", first), ("U1.java", second), ("H.java", header)];
    for jdk in jdk::discover().iter().filter(|jdk| jdk.feature >= 21) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        compile_library(jdk, root, &library);
        compile_library(jdk, root, &[("E", "package l; public enum E { P }")]);
        let extra = [
            "-processor",
            "l.Proc",
            "--add-exports",
            "nosuch/p=ALL-UNNAMED",
        ];
        compare_reads_with(jdk, root, &extra, &sources, 6);
        std::fs::create_dir_all(root.join("src/p")).unwrap();
        std::fs::write(root.join("src/p/Imp.java"), "package p; class Imp { }").unwrap();
        let extra = [
            "-processor",
            "l.Proc",
            "-sourcepath",
            "src",
            "-implicit:class",
        ];
        let implicit = [
            ("H.java", header),
            ("U2.java", "package p; class U2 { Imp i; }"),
        ];
        compare_reads_with(jdk, root, &extra, &implicit, 2);
    }
}

#[test]
fn class_files_read_by_shared_constants_keep_their_position() {
    let library = [
        (
            "An",
            "package l; public @interface An { int x() default 0; }",
        ),
        (
            "C",
            "package l; @Deprecated @An(x = 1) public class C { public static final int K = 1; }",
        ),
        (
            "D",
            "package l; @Deprecated @An(x = 2) public class D { public static final int K = 2; }",
        ),
    ];
    let first = "import l.*;\nclass U0 {\n    static final int R = 1;\n    static final int Q = D.K;\n    static final int S = Q + C.K;\n}\n";
    let second = "class U1 { static final int Q = U0.Q + 1; static final int S = U0.S + Q; }";
    for jdk in jdk::discover()
        .iter()
        .filter(|jdk| (17..27).contains(&jdk.feature))
    {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        compile_library(jdk, root, &library);
        std::fs::remove_file(root.join("lib/l/An.class")).unwrap();
        compare_reads(jdk, root, &[("U0.java", first), ("U1.java", second)], 60);
    }
}
