use std::fs;
use std::io::Write;
use std::process::Command;

use merapi_testkit::{Jdk, jdk};

struct Work {
    dir: tempfile::TempDir,
    jdk: Jdk,
}

impl Work {
    fn new() -> Option<Work> {
        let Some(jdk) = jdk::latest() else {
            assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
            return None;
        };
        let dir = tempfile::tempdir().unwrap();
        Some(Work { dir, jdk })
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn jar(&self, name: &str, entries: &[(&str, &[u8])]) {
        let path = self.dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (entry, bytes) in entries {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file(*entry, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn ecj(&self, args: &str) -> (String, String) {
        let args = args.replace("JRT", "jdk/lib/jrt-fs.jar");
        let args = args.replace('|', if cfg!(windows) { ";" } else { ":" });
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .arg("--mode=ecj")
            .args(args.split_whitespace())
            .current_dir(self.dir.path())
            .env("JAVA_HOME", &self.jdk.home)
            .env("CLASSPATH", ".")
            .env("LC_ALL", "C.UTF-8")
            .output()
            .unwrap();
        let shown = |bytes| self.shown(&String::from_utf8(bytes).unwrap());
        (shown(output.stdout), shown(output.stderr))
    }

    fn class(&self, name: &str, source: &str) -> Vec<u8> {
        self.write(&format!("lib/{name}.java"), source);
        let (_, errors) = self.ecj(&format!("-8 -proc:none -cp lib -d classes lib/{name}.java"));
        assert_eq!(errors, "");
        fs::read(self.dir.path().join(format!("classes/{name}.class"))).unwrap()
    }

    fn read(&self, name: &str) -> String {
        self.shown(&fs::read_to_string(self.dir.path().join(name)).unwrap())
    }

    fn shown(&self, text: &str) -> String {
        let canonical = fs::canonicalize(self.dir.path()).unwrap();
        let canonical = canonical.to_string_lossy();
        let given = self.dir.path().to_string_lossy();
        let plain = canonical.trim_start_matches(r"\\?\");
        let text = text.replace("\r\n", "\n");
        let text = text.replace(&*canonical, "ROOT").replace(plain, "ROOT");
        text.replace(&*given, "ROOT").replace('\\', "/")
    }

    fn exists(&self, name: &str) -> bool {
        self.dir.path().join(name).exists()
    }
}

#[cfg(unix)]
#[test]
fn path_entries_are_searched_like_ecj() {
    let Some(work) = Work::new() else {
        return;
    };
    std::os::unix::fs::symlink(&work.jdk.home, work.dir.path().join("jdk")).unwrap();
    let a = work.class("p/A", "package p; public class A { }");
    let b = work.class("p/B", "package p; public class B { }");
    let manifest = |jar: &str, text: &str| {
        work.jar(jar, &[("META-INF/MANIFEST.MF", text.as_bytes())]);
    };
    work.jar("jars/a.jar", &[("p/A.class", &a)]);
    work.jar(
        "jars/sub/b.jar",
        &[
            ("META-INF/MANIFEST.MF", b"Class-Path: ../ab.jar ../a.jar\n"),
            ("p/B.class", &b),
        ],
    );
    work.jar("ext/b.jar", &[("p/B.class", &b)]);
    work.jar(
        "sources.jar",
        &[("p/A.java", b"package p; public class A { }")],
    );
    manifest("jars/ab.jar", "Class-Path: a.jar sub/b.jar none.jar\n");
    manifest(
        "jars/twice.jar",
        "Class-Path: a.jar\n\nClass-Path: sub/b.jar\n",
    );
    manifest("jars/unended.jar", "Class-Path: a.jar");
    manifest("jars/empty.jar", "Class-Path: \n");
    manifest("jars/glued.jar", "Class-Path:a.jar\n");
    work.write("bad.jar", "not an archive");
    work.write("X.java", "class X { p.A a; }");
    work.write("Y.java", "class Y { p.A a; p.B b; }");
    let missing = |file: &str, column: usize, name: &str| {
        let line = fs::read_to_string(work.dir.path().join(file)).unwrap();
        format!(
            "----------\n1. ERROR in ROOT/{file} (at line 1)\n\t{line}\n\t{}{}\n{name}\n----------\n1 problem (1 error)\n",
            " ".repeat(column),
            "^".repeat(if name.starts_with("p.B") { 3 } else { 1 }),
        )
    };
    let no_a = missing("X.java", 10, "p cannot be resolved to a type");
    let no_b = missing("Y.java", 17, "p.B cannot be resolved to a type");
    let invalid = |jar: &str| {
        format!("invalid Class-Path header in manifest of jar file: ROOT/jars/{jar}.jar\n")
    };
    let restricted = |rule: &str| {
        format!(
            "----------\n1. WARNING in ROOT/X.java (at line 1)\n\tclass X {{ p.A a; }}\n\t          ^^^\nDiscouraged access: The type 'A' is not API (restriction on classpath entry '{rule}')\n----------\n1 problem (1 warning)\n"
        )
    };
    for (args, expected) in [
        ("-cp jars/ab.jar Y.java", String::new()),
        ("-cp jars/sub/b.jar Y.java", String::new()),
        ("-cp jars/ab.jar[~p/A] X.java", restricted("jars/ab.jar")),
        ("-cp jars/ab.jar[+p/B] -cp jars/a.jar[~p/A] X.java", String::new()),
        (
            "-cp jars/twice.jar Y.java",
            "multiple Class-Path headers in manifest of jar file: ROOT/jars/twice.jar\n".into(),
        ),
        ("-cp jars/unended.jar X.java", invalid("unended") + &no_a),
        ("-cp jars/empty.jar X.java", invalid("empty") + &no_a),
        ("-cp jars/glued.jar X.java", invalid("glued") + &no_a),
        (
            "-cp none:none.jar:bad.jar:jars/a.jar X.java",
            "incorrect classpath: none\nFile provided via -classpath is not a valid jar: ROOT/bad.jar\n"
                .into(),
        ),
        ("-cp . -extdirs jars:ext Y.java", String::new()),
        ("-cp . -extdirs jars Y.java", no_b.clone()),
        ("-cp . -endorseddirs jars:ext Y.java", String::new()),
        (
            "-cp . -extdirs jars/a.jar X.java",
            "incorrect ext dir entry; ROOT/jars/a.jar must be a directory\n".to_string() + &no_a,
        ),
        ("-cp . -bootclasspath JRT:jars/a.jar X.java", String::new()),
        ("-cp . -bootclasspath JRT:jars/ab.jar X.java", no_a.clone()),
        ("-cp . -sourcepath sources.jar X.java", String::new()),
    ] {
        let (_, errors) = work.ecj(&format!("-8 -proc:none -d none {args}"));
        assert_eq!(errors, expected, "{args}");
    }
}

#[cfg(unix)]
#[test]
fn sources_go_to_the_directory_of_their_entry_like_ecj() {
    let Some(work) = Work::new() else {
        return;
    };
    std::os::unix::fs::symlink(&work.jdk.home, work.dir.path().join("jdk")).unwrap();
    work.write("src/p/A.java", "package p; public class A { class I { } }");
    work.write("main/X.java", "class X { p.A a; }");
    for (args, written, absent) in [
        (
            "-sourcepath src[-d a] -d b main/X.java",
            &["a/p/A.class", "a/p/A$I.class", "b/X.class"][..],
            &["b/p"][..],
        ),
        (
            "-sourcepath src[-d a] main/X.java",
            &["a/p/A.class", "main/X.class"],
            &["src/p/A.class"],
        ),
        (
            "-cp src[-d a] -d none main/X.java",
            &["a/p/A.class"],
            &["main/X.class"],
        ),
        (
            "-cp src[-d none] -d b main/X.java",
            &["b/X.class"],
            &["b/p", "src/p/A.class"],
        ),
        (
            "-bootclasspath JRT:src[-d a] -d b main/X.java",
            &["a/p/A.class", "b/X.class"],
            &["b/p"],
        ),
        (
            "-cp src -d b main[-d a]",
            &["a/X.class", "b/p/A.class"],
            &["a/p"],
        ),
        (
            "-cp . -d b src[-d a] main",
            &["a/p/A.class", "b/X.class"],
            &["b/p"],
        ),
        (
            "-cp . -d b src[-d none] main",
            &["b/X.class"],
            &["b/p", "src/p/A.class"],
        ),
    ] {
        for name in ["a", "b"] {
            let _ = fs::remove_dir_all(work.dir.path().join(name));
        }
        for name in ["main/X.class", "src/p/A.class", "src/p/A$I.class"] {
            let _ = fs::remove_file(work.dir.path().join(name));
        }
        let (_, errors) = work.ecj(&format!("-8 -proc:none {args}"));
        assert_eq!(errors, "", "{args}");
        for name in written {
            assert!(work.exists(name), "{args}: {name}");
        }
        for name in absent {
            assert!(!work.exists(name), "{args}: {name}");
        }
    }
}

#[test]
fn folders_without_optional_problems_match_ecj() {
    let Some(work) = Work::new() else {
        return;
    };
    let source = "class X { java.util.List l; /** @param */ void f() { int i; } }";
    work.write("src/X.java", source);
    work.write(
        "src/TODO/Y.java",
        "class Y { void f() { int i; // TODO y\n a++; } }",
    );
    work.write("srcs/Z.java", "@SuppressWarnings(\"unused\") class Z { }");
    let sources = "src/X.java src/TODO/Y.java srcs/Z.java";
    let headers = |args: &str| -> Vec<String> {
        let (_, errors) = work.ecj(&format!("-21 -proc:none -d none {args} {sources}"));
        let lines = errors.lines().filter(|line| line.contains(". "));
        let lines = lines.filter(|line| line.contains(" in ROOT"));
        lines.map(str::to_string).collect()
    };
    let error = "ERROR in ROOT/src/TODO/Y.java (at line 2)";
    let task = "WARNING in ROOT/src/TODO/Y.java (at line 1)";
    let token = "INFO in ROOT/srcs/Z.java (at line 1)";
    for (args, expected) in [
        ("-nowarn:[src|missing]", vec![error, token]),
        ("-nowarn:[src/TODO|src/../srcs] -nowarn:[src]", vec![error]),
        ("-warn:+tasks(TODO) -nowarn:[src]", vec![task, error, token]),
        (
            "-err:+unused -nowarn:[srcs]",
            vec![
                "WARNING in ROOT/src/X.java (at line 1)",
                "ERROR in ROOT/src/X.java (at line 1)",
                error,
            ],
        ),
    ] {
        let expected = expected.iter().enumerate();
        let expected: Vec<String> = expected.map(|(i, d)| format!("{}. {d}", i + 1)).collect();
        assert_eq!(headers(args), expected, "{args}");
    }
    work.write("s/A.java", "class A { void f() { int i; } }");
    let args = "-21 -proc:none -err:+unusedLocal -d o s/A.java";
    let (_, errors) = work.ecj(&format!("{args} -nowarn:[s]"));
    assert_eq!((errors.as_str(), work.exists("o/A.class")), ("", true));
    fs::remove_file(work.dir.path().join("o/A.class")).unwrap();
    let (_, errors) = work.ecj(args);
    assert!(errors.contains("ERROR in ROOT/s/A.java"), "{errors}");
    assert!(!work.exists("o/A.class"));
}

#[test]
fn unwritten_classes_are_reported_like_ecj() {
    let Some(work) = Work::new() else {
        return;
    };
    work.write("X.java", "package p.q; class X { }");
    work.write("file", "");
    work.write("a/p", "");
    work.write("b/p/q", "");
    work.write("c/p/q/X.class/f", "");
    for (directory, reason) in [
        (
            "file",
            "Regular file ROOT/file cannot be used as output directory",
        ),
        (
            "file/out",
            "Could not create output directory ROOT/file/out",
        ),
        (
            "a",
            "Regular file ROOT/a/p cannot be used as output directory",
        ),
        (
            "b",
            "Regular file ROOT/b/p/q cannot be used as output directory",
        ),
        (
            "c",
            match cfg!(windows) {
                true => "c/p/q/X.class",
                false => "c/p/q/X.class: Is a directory",
            },
        ),
    ] {
        let (_, errors) = work.ecj(&format!("-21 -proc:none -d {directory} X.java"));
        let expected = format!(
            "No .class file created for file p/q/X.class in {directory} because of an IOException: {reason}\n"
        );
        assert_eq!(errors, expected);
    }
}

#[test]
fn external_annotations_match_ecj() {
    let Some(work) = Work::new() else {
        return;
    };
    for name in ["NonNull", "Nullable"] {
        work.write(
            &format!("annotations/org/eclipse/jdt/annotation/{name}.java"),
            &format!(
                "package org.eclipse.jdt.annotation; import java.lang.annotation.*; @Target(ElementType.TYPE_USE) public @interface {name} {{ }}"
            ),
        );
    }
    let class = "package p; public class L<T> { public T t; public T get() { return t; } public String m(String s) { return s; } }";
    let source = class
        .replace("package p", "package q")
        .replace("class L<T>", "class S<T>");
    let binary = work.class("p/L", class);
    work.jar("lib.jar", &[("p/L.class", &binary)]);
    work.write("sources/q/S.java", &source);
    let file = |name: &str| {
        format!(
            "class {name}\nm\n (Ljava/lang/String;)Ljava/lang/String;\n (L1java/lang/String;)L0java/lang/String;\n"
        )
    };
    work.write("eea/p/L.eea", &file("p/L"));
    work.write("eea/q/S.eea", &file("q/S"));
    work.write("wrong/p/L.eea", &file("p/M"));
    work.jar(
        "eea.jar",
        &[
            ("p/L.eea", file("p/L").as_bytes()),
            ("q/S.eea", file("q/S").as_bytes()),
        ],
    );
    work.write(
        "X.java",
        "import org.eclipse.jdt.annotation.*;\nclass X {\nint a(p.L<String> l) { return l.m(null).length(); }\nint b(q.S<String> s) { return s.m(null).length(); }\n@NonNull String c(p.L<@NonNull String> l) { return l.get(); }\n}\n",
    );
    for (args, expected) in [
        ("-cp lib.jar", ["INFO 5"].as_slice()),
        (
            "-cp lib.jar -annotationpath eea",
            &["WARNING 3", "WARNING 3"],
        ),
        (
            "-cp lib.jar -annotationpath eea SOURCE",
            &["WARNING 3", "WARNING 3", "WARNING 4", "WARNING 4"],
        ),
        (
            "-cp lib.jar -annotationpath eea.jar SOURCE",
            &["WARNING 3", "WARNING 3"],
        ),
        ("-cp lib.jar -annotationpath wrong", &["WARNING 5"]),
        ("-cp classes -annotationpath wrong", &["INFO 5"]),
        ("-cp classes -annotationpath CLASSPATH", &["WARNING 5"]),
        (
            "-cp lib.jar|eea.jar -annotationpath CLASSPATH",
            &["WARNING 3", "WARNING 3"],
        ),
        (
            "-cp eea|lib.jar -annotationpath CLASSPATH SOURCE",
            &["WARNING 3", "WARNING 3", "WARNING 4", "WARNING 4"],
        ),
    ] {
        let (_, errors) = work.ecj(&format!(
            "-21 -proc:none -d none -sourcepath annotations|sources -warn:+nullAnnot,null {args} X.java"
        ).replace("SOURCE", "sources/q/S.java"));
        let mut found = Vec::new();
        for line in errors
            .lines()
            .filter(|line| line.contains(" in ROOT/X.java"))
        {
            let (kind, place) = line.split_once(" in ROOT/X.java (at line ").unwrap();
            let kind = kind.rsplit(' ').next().unwrap();
            found.push(format!("{kind} {}", place.trim_end_matches(')')));
        }
        assert_eq!(found, expected, "{args}\n{errors}");
    }
}

fn unnumbered(text: &str) -> String {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .fold(String::new(), |out, line| out + line + "\n")
}

#[test]
fn verbose_compilations_match_ecj() {
    let Some(work) = Work::new() else {
        return;
    };
    work.write(
        "src/p/A.java",
        "package p; public class A implements java.io.Serializable { B b; }",
    );
    work.write(
        "src/p/B.java",
        "package p; class B { java.util.Set<String> s; }",
    );
    work.write(
        "X.java",
        "import java.util.List;\n@SuppressWarnings(\"unused\") class X extends p.A { void f(List<Integer> l) { System.out.println(\"a\"); } }\n",
    );
    work.write("Y.java", "interface Y extends Runnable { Zork z(); }\n");
    let (shown, errors) = work.ecj("-8 -proc:none -nowarn -verbose -cp src -d out X.java");
    assert_eq!(errors, "");
    let expected = [
        "[parsing    ROOT/X.java - #1/1]",
        "[parsing    ROOT/src/p/A.java - #2/2]",
        "[reading    java/lang/Object.class]",
        "[reading    java/io/Serializable.class]",
        "[reading    java/lang/SuppressWarnings.class]",
        "[reading    java/lang/String.class]",
        "[analyzing  ROOT/X.java - #1/2]",
        "[reading    java/util/List.class]",
        "[reading    java/lang/Integer.class]",
        "[reading    java/lang/System.class]",
        "[reading    java/io/PrintStream.class]",
        "[writing    X.class - #1]",
        "[completed  ROOT/X.java - #1/2]",
        "[analyzing  ROOT/src/p/A.java - #2/2]",
        "[parsing    ROOT/src/p/B.java - #3/3]",
        "[writing    p/A.class - #2]",
        "[completed  ROOT/src/p/A.java - #2/3]",
        "[analyzing  ROOT/src/p/B.java - #3/3]",
        "[reading    java/util/Set.class]",
        "[writing    p/B.class - #3]",
        "[completed  ROOT/src/p/B.java - #3/3]",
        "[3 units compiled]",
        "[3 .class files generated]",
    ];
    assert_eq!(shown.lines().collect::<Vec<_>>(), expected);
    let (shown, _) = work.ecj("-8 -proc:none -nowarn -verbose -cp src -d out Y.java");
    let shown: Vec<_> = shown.lines().collect();
    let count = shown.len();
    assert_eq!(
        shown[count - 2..],
        ["[completed  ROOT/Y.java - #1/1]", "[1 unit compiled]"]
    );
}

#[test]
fn logs_match_ecj() {
    let Some(work) = Work::new() else {
        return;
    };
    work.write(
        "p/X.java",
        "package p; class X { void g(Zork z) { } // TODO \u{1f600} <b>\n\tvoid f() { int i; } }\n",
    );
    let args = "-8 -proc:none -proceedOnError -repeat 2 -progress -warn:+tasks(TODO) -cp .|none -d out p/X.java";
    let (shown, errors) = work.ecj(&format!("{args} -log a.txt"));
    let count = "[1 .class file generated]\n";
    let repeated = |i: usize| format!("[repetition {i}/2]\n");
    let expected = format!("Compiling\n{}{count}{}{count}\n", repeated(1), repeated(2));
    assert_eq!(shown, expected);
    let (pending, problems) = errors.split_at(errors.find("--").unwrap());
    assert_eq!(pending, "incorrect classpath: none\n");
    let problems = &problems[..problems.len() / 2];
    assert_eq!(errors, format!("{pending}{problems}{problems}"));
    let log = work.read("a.txt");
    let expected = format!(
        "{pending}Compiling\n{}{problems}{count}{}{problems}{count}",
        repeated(1),
        repeated(2)
    );
    assert_eq!(unnumbered(&log), expected);
    let (_, shortened) = work.ecj(&format!("{args} -log a.xml"));
    assert_eq!(shortened, format!("{pending}{0}{0}", problems.trim_end()));
    let log = work.read("a.xml");
    let end = log.split_once("\t</classpaths>\n").unwrap().1;
    let expected = include_str!("ecj_command_line/log.xml").replace("\r\n", "\n");
    assert_eq!(end, expected);
    assert!(
        log.contains("\t\t<argument value=\"-warn:+tasks(TODO)\"/>\n"),
        "{log}"
    );
    let option = "\t\t<option key=\"org.eclipse.jdt.core.compiler.taskTags\" value=\"TODO\"/>\n";
    assert!(log.contains(option), "{log}");
}

#[test]
fn long_options_take_their_value_after_an_equals_sign_like_ecj() {
    let Some(work) = Work::new() else {
        return;
    };
    work.write("module-info.java", "module m { }");
    for (args, versioned) in [("", true), ("-proc:none", false)] {
        let args = format!("{args} -d out --release=21 --module-version=4.5-x module-info.java");
        assert_eq!(work.ecj(&args), (String::new(), String::new()));
        let bytes = fs::read(work.dir.path().join("out/module-info.class")).unwrap();
        assert_eq!(bytes[7], 65);
        assert_eq!(bytes.windows(5).any(|w| w == b"4.5-x"), versioned);
    }
    let (_, errors) = work.ecj("-proc:none -d out --enable-preview=x module-info.java");
    assert_eq!(errors, "Unrecognized option : --enable-preview=x\n");
    for (version, reason) in [
        ("a", "Version string does not start with a number"),
        ("1-", "Empty pre-release"),
        ("1+", "Empty pre-release"),
        ("1-a+", "Empty pre-release"),
    ] {
        let args = format!("-21 -proc:none -d out --module-version {version} module-info.java");
        let expected = format!("{version}: {reason}\n");
        assert_eq!(work.ecj(&args), (String::new(), expected));
    }
}
