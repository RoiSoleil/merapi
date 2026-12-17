use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn setup() -> Option<(tempfile::TempDir, PathBuf, merapi_testkit::Jdk)> {
    let jdk = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21)?;
    let dir = tempfile::tempdir().unwrap();
    let processors = merapi_testkit::processors::build(&jdk, dir.path());
    let src = dir.path().join("src").join("p");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("A.java"),
        "package p;\n@org.merapi.testproc.Gen\npublic class A { String s = AGen.hello(); }\n",
    )
    .unwrap();
    Some((dir, processors, jdk))
}

fn merapi(dir: &Path, jdk: &merapi_testkit::Jdk, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command
        .current_dir(dir)
        .env("JAVA_HOME", &jdk.home)
        .env("MERAPI_CACHE_DIR", dir.join("cache"))
        .env_remove("CLASSPATH")
        .args(args);
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn check(output: &Output) {
    assert!(
        output.status.success(),
        "{}{}",
        text(&output.stdout),
        text(&output.stderr)
    );
}

#[test]
fn xprint_goes_to_stdout() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let output = merapi(dir.path(), &jdk, &["--mode=javac", "-Xprint", "-d", "out"])
        .arg("-cp")
        .arg(&processors)
        .arg("src/p/A.java")
        .output()
        .unwrap();
    assert!(
        text(&output.stdout).contains("java.lang.String s;"),
        "{}",
        text(&output.stderr)
    );
    assert!(!text(&output.stderr).contains("java.lang.String s;"));
}

#[test]
fn class_path_from_the_environment() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let output = merapi(dir.path(), &jdk, &["--mode=javac", "-d", "out"])
        .env("CLASSPATH", &processors)
        .arg("-processorpath")
        .arg(&processors)
        .arg("src/p/A.java")
        .output()
        .unwrap();
    check(&output);
    assert!(dir.path().join("out/p/AGen.class").is_file());
}

#[test]
fn ecj_options_stay_out_of_the_host() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let output = merapi(
        dir.path(),
        &jdk,
        &[
            "--mode=ecj",
            "-1.8",
            "-warn:+unused",
            "-log",
            "build.log",
            "-d",
            "out",
        ],
    )
    .arg("-cp")
    .arg(&processors)
    .arg("-processorpath")
    .arg(&processors)
    .arg("src/p/A.java")
    .output()
    .unwrap();
    check(&output);
    assert!(dir.path().join("out/p/AGen.class").is_file());
}

#[test]
fn processor_exception_exit_code() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let output = merapi(
        dir.path(),
        &jdk,
        &["--mode=javac", "-Agen.throw", "-d", "out"],
    )
    .arg("-cp")
    .arg(&processors)
    .arg("-processorpath")
    .arg(&processors)
    .arg("src/p/A.java")
    .output()
    .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(text(&output.stderr).contains("An annotation processor threw an uncaught exception."));
}

#[test]
fn plugin_listener_exception() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    std::fs::write(dir.path().join("src/p/B.java"), "package p;\nclass B {}\n").unwrap();
    let output = merapi(
        dir.path(),
        &jdk,
        &["--mode=javac", "-Xplugin:Throw", "-d", "out"],
    )
    .arg("-processorpath")
    .arg(&processors)
    .arg("src/p/B.java")
    .output()
    .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(
        stderr.starts_with("Exception in thread \"main\" java.lang.RuntimeException"),
        "{stderr}"
    );
    assert!(stderr.contains("listener failed"));
    assert!(!dir.path().join("out/p/B.class").exists());
}

#[test]
fn plugin_init_error_is_abnormal() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    std::fs::write(dir.path().join("src/p/B.java"), "package p;\nclass B {}\n").unwrap();
    let output = merapi(
        dir.path(),
        &jdk,
        &["--mode=javac", "-Xplugin:Throw init", "-d", "out"],
    )
    .arg("-processorpath")
    .arg(&processors)
    .arg("src/p/B.java")
    .output()
    .unwrap();
    assert_eq!(output.status.code(), Some(4));
    let stderr = text(&output.stderr);
    assert!(
        stderr.starts_with("An exception has occurred in the compiler"),
        "{stderr}"
    );
    assert!(
        stderr.contains("java.lang.LinkageError: init failed"),
        "{stderr}"
    );
    assert!(!dir.path().join("out/p/B.class").exists());
}

#[test]
fn shared_archive_of_the_host() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let run = || {
        merapi(dir.path(), &jdk, &["--mode=javac", "-d", "out"])
            .arg("-cp")
            .arg(&processors)
            .arg("-processorpath")
            .arg(&processors)
            .arg("src/p/A.java")
            .output()
            .unwrap()
    };
    let first = run();
    check(&first);
    let archives = std::fs::read_dir(dir.path().join("cache"))
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jsa"))
        .count();
    assert_eq!(archives, 1);
    let second = run();
    check(&second);
    assert_eq!(text(&first.stderr), text(&second.stderr));
    assert!(dir.path().join("out/p/AGen.class").is_file());
}

#[test]
fn plugins_reach_javac_internals() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    std::fs::write(dir.path().join("src/p/B.java"), "package p;\nclass B {}\n").unwrap();
    let output = merapi(
        dir.path(),
        &jdk,
        &["--mode=javac", "-Xplugin:Internal", "-d", "out"],
    )
    .arg("-processorpath")
    .arg(&processors)
    .arg("src/p/B.java")
    .output()
    .unwrap();
    check(&output);
    assert!(
        text(&output.stderr).contains("Note: internal FLOW"),
        "{}",
        text(&output.stderr)
    );
    assert!(dir.path().join("out/p/B.class").is_file());
}

#[test]
fn edited_units_replace_relative_sources_while_the_host_starts() {
    edited_relative_sources(60, 3);
}

#[test]
#[ignore = "stress variant of edited_units_replace_relative_sources_while_the_host_starts"]
fn edited_units_replace_relative_sources_while_the_host_starts_stress() {
    edited_relative_sources(400, 40);
}

fn edited_relative_sources(count: usize, runs: usize) {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let src = dir.path().join("src").join("q");
    std::fs::create_dir_all(&src).unwrap();
    let mut uses = String::from("package q;\npublic class Use {\n    int all() {\n");
    let mut sum = String::from("        return 0");
    for i in 0..count {
        std::fs::write(
            src.join(format!("C{i}.java")),
            format!(
                "package q;\n@org.merapi.testproc.Edit\npublic class C{i} {{\n    int v{i};\n}}\n"
            ),
        )
        .unwrap();
        sum.push_str(&format!(" + new C{i}().getV{i}()"));
    }
    uses.push_str(&sum);
    uses.push_str(";\n    }\n}\n");
    std::fs::write(src.join("Use.java"), uses).unwrap();
    let mut files: Vec<String> = (0..count).map(|i| format!("src/q/C{i}.java")).collect();
    files.push("src/q/Use.java".to_string());
    for _ in 0..runs {
        let out = dir.path().join("out-edit");
        let _ = std::fs::remove_dir_all(&out);
        let output = merapi(
            dir.path(),
            &jdk,
            &["--mode=javac", "-proc:full", "-d", "out-edit"],
        )
        .arg("-cp")
        .arg(&processors)
        .arg("-processorpath")
        .arg(&processors)
        .args(&files)
        .output()
        .unwrap();
        check(&output);
        assert!(out.join("q/Use.class").is_file());
    }
}

#[test]
fn generated_sources_join_the_patched_module() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    let main = root.join("main");
    std::fs::create_dir_all(main.join("q")).unwrap();
    std::fs::write(
        main.join("module-info.java"),
        "module m {\n    exports q;\n}\n",
    )
    .unwrap();
    std::fs::write(
        main.join("q/Api.java"),
        "package q;\npublic interface Api {}\n",
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-d", "main-out", "main/module-info.java", "main/q/Api.java"])
        .status()
        .unwrap();
    assert!(status.success());
    let args = |out: &str, generated: &str| -> Vec<String> {
        vec![
            "-d".into(),
            out.into(),
            "-s".into(),
            generated.into(),
            "--module-path".into(),
            "main-out".into(),
            "-cp".into(),
            processors.display().to_string(),
            "-processorpath".into(),
            processors.display().to_string(),
            "--patch-module".into(),
            format!(
                "m={}",
                std::env::join_paths(["main-out", "src"])
                    .unwrap()
                    .to_string_lossy()
            ),
            "--add-reads".into(),
            "m=ALL-UNNAMED".into(),
            "src/p/A.java".into(),
        ]
    };
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .args(args("javac-out", "javac-gen"))
        .output()
        .unwrap();
    check(&expected);
    let actual = merapi(root, &jdk, &["--mode=javac"])
        .args(args("merapi-out", "merapi-gen"))
        .output()
        .unwrap();
    check(&actual);
    assert!(root.join("merapi-out/p/AGen.class").is_file());
}

const NEW_PACKAGE_PROCESSOR: &str = "package gen;\n\
import java.io.Writer;\n\
import java.util.Set;\n\
import javax.annotation.processing.AbstractProcessor;\n\
import javax.annotation.processing.RoundEnvironment;\n\
import javax.annotation.processing.SupportedAnnotationTypes;\n\
import javax.lang.model.SourceVersion;\n\
import javax.lang.model.element.TypeElement;\n\
@SupportedAnnotationTypes(\"*\")\n\
public class NewPackage extends AbstractProcessor {\n\
    private boolean done;\n\
    @Override\n\
    public SourceVersion getSupportedSourceVersion() {\n\
        return SourceVersion.latestSupported();\n\
    }\n\
    @Override\n\
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment env) {\n\
        if (done) {\n\
            return false;\n\
        }\n\
        done = true;\n\
        try (Writer w = processingEnv.getFiler().createSourceFile(\"p.gen.Config\").openWriter()) {\n\
            w.write(\"package p.gen;\\npublic class Config { public static String name() { return \\\"config\\\"; } }\\n\");\n\
        } catch (java.io.IOException e) {\n\
            throw new RuntimeException(e);\n\
        }\n\
        return false;\n\
    }\n\
}\n";

#[test]
fn generated_packages_join_the_patched_module() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("proc/gen/NewPackage.java", NEW_PACKAGE_PROCESSOR);
    write("main/module-info.java", "module m {\n    exports q;\n}\n");
    write("main/q/Api.java", "package q;\npublic interface Api {}\n");
    write(
        "test/p/UseTest.java",
        "package p;\npublic class UseTest implements q.Api {\n    String name = p.gen.Config.name();\n}\n",
    );
    for args in [
        &["-d", "proc-out", "proc/gen/NewPackage.java"][..],
        &["-d", "main-out", "main/module-info.java", "main/q/Api.java"][..],
    ] {
        let status = Command::new(jdk.javac())
            .current_dir(root)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let patch_spec = format!(
        "m={}",
        std::env::join_paths(["main-out", "test"])
            .unwrap()
            .to_string_lossy()
    );
    let args = |out: &str, generated: &str| -> Vec<String> {
        [
            "-d",
            out,
            "-s",
            generated,
            "--module-path",
            "main-out",
            "-processorpath",
            "proc-out",
            "-processor",
            "gen.NewPackage",
            "--patch-module",
            patch_spec.as_str(),
            "--add-reads",
            "m=ALL-UNNAMED",
            "test/p/UseTest.java",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    };
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .args(args("javac-out", "javac-gen"))
        .output()
        .unwrap();
    check(&expected);
    let actual = merapi(root, &jdk, &["--mode=javac"])
        .args(args("merapi-out", "merapi-gen"))
        .output()
        .unwrap();
    check(&actual);
    assert!(root.join("merapi-out/p/gen/Config.class").is_file());
}

const SHIFTING_PROCESSOR: &str = "package gen;\n\
import java.io.Writer;\n\
import java.util.Set;\n\
import javax.annotation.processing.AbstractProcessor;\n\
import javax.annotation.processing.RoundEnvironment;\n\
import javax.annotation.processing.SupportedAnnotationTypes;\n\
import javax.lang.model.SourceVersion;\n\
import javax.lang.model.element.TypeElement;\n\
@SupportedAnnotationTypes(\"*\")\n\
public class Shift extends AbstractProcessor {\n\
    private int round;\n\
    @Override\n\
    public SourceVersion getSupportedSourceVersion() {\n\
        return SourceVersion.latestSupported();\n\
    }\n\
    @Override\n\
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment env) {\n\
        round++;\n\
        String name = round == 1 ? \"AAA\" : round == 2 ? \"AAB\" : null;\n\
        if (name == null) {\n\
            return false;\n\
        }\n\
        try (Writer w = processingEnv.getFiler().createSourceFile(\"p.\" + name).openWriter()) {\n\
            w.write(\"package p;\\npublic class \" + name + \" {\\n    Runnable r = () -> {};\\n    Object o = new Object() {};\\n    class In { Object p = new Object() {}; }\\n    int f() { class L {} return new L().hashCode(); }\\n}\\n\");\n\
        } catch (java.io.IOException e) {\n\
            throw new RuntimeException(e);\n\
        }\n\
        return false;\n\
    }\n\
}\n";

fn class_bytes(dir: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            class_bytes(&path, base, out);
        } else {
            let name = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            out.push((name, std::fs::read(&path).unwrap()));
        }
    }
}

#[test]
fn generated_sources_sorted_before_existing_ones_keep_their_classes() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("proc/gen/Shift.java", SHIFTING_PROCESSOR);
    let body = |name: &str, uses: &str| {
        format!(
            "package p;\npublic class {name} {{\n    Runnable r = () -> System.out.println(new {uses}());\n    Object o = new Object() {{ public String toString() {{ return \"{name}\"; }} }};\n    class In {{ Object p = new Object() {{}}; Runnable q = () -> {{}}; }}\n    int f() {{ class L {{ int g() {{ return 1; }} }} return new L().g() + new Object() {{}}.hashCode(); }}\n}}\n"
        )
    };
    write("src/p/B.java", &body("B", "AAA"));
    write("src/p/C.java", &body("C", "AAB"));
    let status = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-d", "proc-out", "proc/gen/Shift.java"])
        .status()
        .unwrap();
    assert!(status.success());
    let args = |out: &str, generated: &str| -> Vec<String> {
        [
            "-d",
            out,
            "-s",
            generated,
            "-processorpath",
            "proc-out",
            "-processor",
            "gen.Shift",
            "src/p/B.java",
            "src/p/C.java",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    };
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .args(args("javac-out", "javac-gen"))
        .output()
        .unwrap();
    check(&expected);
    let want = merapi_testkit::oracle::class_shapes(&jdk, &root.join("javac-out")).unwrap();
    let mut serial: Option<Vec<(String, Vec<u8>)>> = None;
    for jobs in ["--jobs=1", "--jobs=2", "--jobs=8"] {
        let out = format!("merapi-out{jobs}");
        let generated = format!("merapi-gen{jobs}");
        let actual = merapi(root, &jdk, &["--mode=javac", jobs])
            .args(args(&out, &generated))
            .output()
            .unwrap();
        check(&actual);
        let got = merapi_testkit::oracle::class_shapes(&jdk, &root.join(&out)).unwrap();
        assert_eq!(want, got, "{jobs}");
        let mut bytes = Vec::new();
        class_bytes(&root.join(&out), &root.join(&out), &mut bytes);
        bytes.sort();
        match &serial {
            None => serial = Some(bytes),
            Some(first) => assert!(first == &bytes, "{jobs} differs from --jobs=1"),
        }
    }
}

#[test]
fn probe_skips_the_host_with_mavens_unshared_table_option() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    std::fs::write(dir.path().join("src/p/B.java"), "package p;\nclass B {}\n").unwrap();
    let args = |out: &str| -> Vec<String> {
        vec![
            "-d".into(),
            out.into(),
            "-cp".into(),
            processors.display().to_string(),
            "-proc:full".into(),
            "-XDuseUnsharedTable=true".into(),
            "src/p/B.java".into(),
        ]
    };
    let expected = Command::new(jdk.javac())
        .current_dir(dir.path())
        .args(args("javac-out"))
        .output()
        .unwrap();
    let actual = merapi(dir.path(), &jdk, &["--mode=javac", "--times"])
        .args(args("merapi-out"))
        .output()
        .unwrap();
    assert_eq!(expected.status.code(), actual.status.code());
    let stderr = text(&actual.stderr);
    let (times, rest): (Vec<&str>, Vec<&str>) = stderr
        .lines()
        .partition(|l| l.starts_with("[merapi times]"));
    assert_eq!(
        text(&expected.stderr),
        rest.iter().map(|l| format!("{l}\n")).collect::<String>()
    );
    assert!(times.iter().any(|t| t.contains(" probe ")), "{times:?}");
    assert!(
        times.iter().all(|t| !t.contains(" processing ")),
        "{times:?}"
    );
    assert!(dir.path().join("merapi-out/p/B.class").is_file());
}

#[test]
fn probe_matches_javac_at_each_annotation_position() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let cases: &[(&str, bool, &str)] = &[
        ("class", true, "@Tag public class A {}"),
        ("field", true, "public class A { @Tag int f; }"),
        ("method", true, "public class A { @Tag void m() {} }"),
        ("constructor", true, "public class A { @Tag A() {} }"),
        (
            "parameter",
            true,
            "public class A { void m(@Tag int x) {} }",
        ),
        (
            "constructor-parameter",
            true,
            "public class A { A(@Tag int x) {} }",
        ),
        ("class-type-parameter", true, "public class A<@Tag T> {}"),
        (
            "method-type-parameter",
            true,
            "public class A { <@Tag T> void m() {} }",
        ),
        ("enum-constant", true, "public enum A { @Tag X }"),
        ("record-component", true, "public record A(@Tag int x) {}"),
        (
            "nested-member",
            true,
            "public class A { static class B { class C { @Tag void m() {} } } }",
        ),
        (
            "interface-method",
            true,
            "public interface A { @Tag default void m() {} }",
        ),
        (
            "annotation-element",
            true,
            "public @interface A { @Tag int v() default 0; }",
        ),
        (
            "second-top-level",
            true,
            "public class A {} @Tag class B {}",
        ),
        (
            "inherited",
            true,
            "public class A extends org.merapi.testproc.Base {}",
        ),
        (
            "nested-inherited",
            true,
            "public class A { static class B extends org.merapi.testproc.Base {} }",
        ),
        (
            "bodies",
            false,
            "public class A { Runnable r = () -> { @Tag int x = 0; }; \
             Object o = new Object() { @Tag void m() {} }; void m() { @Tag class L {} } }",
        ),
        (
            "type-use",
            false,
            "public class A { @org.merapi.testproc.TypeTag String f; \
             java.util.List<@org.merapi.testproc.TypeTag String> l; }",
        ),
        ("none", false, "public class A {}"),
    ];
    let root = dir.path();
    let run = |name: &str, present: bool, body: &str| {
        let src = root.join(name).join("p");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(
            src.join("A.java"),
            format!("package p;\nimport org.merapi.testproc.Tag;\n{body}\n"),
        )
        .unwrap();
        let args = |out: &str| -> Vec<String> {
            vec![
                "-d".into(),
                format!("{name}/{out}"),
                "-processorpath".into(),
                processors.display().to_string(),
                "-cp".into(),
                processors.display().to_string(),
                "-processor".into(),
                "org.merapi.testproc.TagProcessor".into(),
                "-Atag.init".into(),
                format!("{name}/p/A.java"),
            ]
        };
        let expected = Command::new(jdk.javac())
            .current_dir(root)
            .args(args("javac-out"))
            .output()
            .unwrap();
        let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
            .args(args("merapi-out"))
            .output()
            .unwrap();
        let stderr = text(&actual.stderr);
        let (times, rest): (Vec<&str>, Vec<&str>) = stderr
            .lines()
            .partition(|l| l.starts_with("[merapi times]"));
        assert_eq!(
            text(&expected.stderr),
            rest.iter().map(|l| format!("{l}\n")).collect::<String>(),
            "{name}"
        );
        assert_eq!(expected.status.code(), actual.status.code(), "{name}");
        let skipped = times.iter().any(|t| !t.contains(" processing "));
        assert_eq!(skipped, !present, "{name}: {times:?}");
    };
    for chunk in cases.chunks(4) {
        std::thread::scope(|scope| {
            for &(name, present, body) in chunk {
                scope.spawn(move || run(name, present, body));
            }
        });
    }
}
