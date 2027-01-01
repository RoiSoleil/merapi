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
fn proc_only_keeps_output_from_analysis_requested_by_a_processor() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("A.java"), "class A {}").unwrap();
    std::fs::write(
        root.join("Observer.java"),
        r#"import javax.annotation.processing.*;
import javax.lang.model.*;
import javax.lang.model.element.*;
import com.sun.source.util.*;
import com.sun.tools.javac.comp.CompileStates.CompileState;
import com.sun.tools.javac.main.JavaCompiler;
import com.sun.tools.javac.processing.JavacProcessingEnvironment;

@SupportedAnnotationTypes("*")
public class Observer extends AbstractProcessor {
    public SourceVersion getSupportedSourceVersion() { return SourceVersion.latest(); }
    public void init(ProcessingEnvironment env) {
        super.init(env);
        var context = ((JavacProcessingEnvironment) env).getContext();
        JavaCompiler.instance(context).shouldStopPolicyIfNoError = CompileState.FLOW;
        JavacTask.instance(env).addTaskListener(new TaskListener() {
            public void finished(TaskEvent event) {
                if (event.getKind() == TaskEvent.Kind.ANALYZE)
                    System.out.println(event.getTypeElement());
            }
        });
    }
    public boolean process(java.util.Set<? extends TypeElement> types, RoundEnvironment round) {
        return false;
    }
}"#,
    )
    .unwrap();
    let mut compiler = Command::new(jdk.javac());
    for package in ["comp", "main", "processing", "util"] {
        compiler.arg(format!(
            "--add-exports=jdk.compiler/com.sun.tools.javac.{package}=ALL-UNNAMED"
        ));
    }
    check(
        &compiler
            .current_dir(root)
            .arg("Observer.java")
            .output()
            .unwrap(),
    );
    let output = merapi(
        root,
        &jdk,
        &[
            "--mode=javac",
            "-XDaccessInternalAPI",
            "-proc:only",
            "-processor",
            "Observer",
            "A.java",
        ],
    )
    .output()
    .unwrap();
    check(&output);
    assert_eq!(text(&output.stdout), "A\n");
    assert!(!root.join("A.class").exists());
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
fn xprint_writes_no_classes() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    std::fs::write(dir.path().join("B.java"), "class B { }\n").unwrap();
    for flags in [&["-Xprint"][..], &["-proc:none", "-Xprint"]] {
        let output = merapi(dir.path(), &jdk, &["--mode=javac", "-d", "out", "B.java"])
            .args(flags)
            .output()
            .unwrap();
        check(&output);
        assert_eq!(text(&output.stdout).contains("class B {"), flags.len() == 1);
        assert!(!dir.path().join("out/B.class").exists(), "{flags:?}");
    }
}

#[test]
fn doclint_and_processing_only_respect_javac_enter_policy() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    for (mode, generated) in [
        ("-proc:full", false),
        ("-proc:only", true),
        ("-proc:none", false),
    ] {
        let out = dir.path().join(&mode[6..]);
        let output = merapi(
            dir.path(),
            &jdk,
            &["--mode=javac", "--should-stop=ifNoError=ENTER", "-Xdoclint"],
        )
        .args([mode, "-cp"])
        .arg(&processors)
        .arg("-d")
        .arg(&out)
        .arg("src/p/A.java")
        .output()
        .unwrap();
        check(&output);
        assert!(
            output.stderr.is_empty(),
            "{}: {}",
            mode,
            text(&output.stderr)
        );
        assert_eq!(out.join("p/AGen.java").is_file(), generated, "{mode}");
        assert!(!out.join("p/A.class").exists(), "{mode}");
    }
}

#[test]
fn processing_options_are_checked_like_javac() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    const REFUSED: &str = "error: Class names, 'java.lang.Runnable', are only accepted if annotation processing is explicitly requested\n";
    for (args, code, expected) in [
        (
            &["-proc:only", "-proc:none"][..],
            2,
            "error: no source files\n".to_string(),
        ),
        (
            &["-A"],
            2,
            "error: -A requires an argument; use '-Akey' or '-Akey=value'\nUsage: javac <options> <source files>\nuse --help for a list of possible options\n".to_string(),
        ),
        (
            &["-Aa..b=c"],
            2,
            "error: key in annotation processor option '-Aa..b=c' is not a dot-separated sequence of identifiers\nUsage: javac <options> <source files>\nuse --help for a list of possible options\n".to_string(),
        ),
        (
            &["-Xplugin:Missing", "java.lang.Runnable"],
            1,
            format!("error: plug-in not found: Missing\n{REFUSED}2 errors\n"),
        ),
    ] {
        let output = merapi(dir.path(), &jdk, &["--mode=javac"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?}");
        assert_eq!(text(&output.stderr), expected, "{args:?}");
    }
}

#[test]
fn version_is_printed_before_compiling() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    std::fs::write(dir.path().join("B.java"), "class B { }\n").unwrap();
    for (args, code) in [
        (&["-version", "-d", "out", "B.java"][..], 0),
        (&["--version", "java.lang.Runnable"], 1),
        (&["-version", "Missing.java"], 0),
        (&["-version", "B.java", "Missing.java"], 2),
        (
            &["-version", "-A\u{20ac}=1", "-Aa\u{203f}b=1", "-Aa\u{301}=1"],
            0,
        ),
        (&["--version", "-Xprint", "java.lang.Runnable"], 0),
    ] {
        let output = merapi(dir.path(), &jdk, &["--mode=javac"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code), "{args:?}");
        assert!(text(&output.stdout).starts_with("javac "), "{args:?}");
    }
    assert!(dir.path().join("out/B.class").is_file());
}

#[test]
fn xprint_accepts_class_names_alone() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    let output = merapi(dir.path(), &jdk, &["--mode=javac", "-Xprint"])
        .arg("java.lang.Runnable")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("public interface Runnable {"));
}

#[test]
fn missing_sources_are_reported_like_javac() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    for (flag, expected) in [
        ("-Xprint", "error: no source files or class names\n"),
        ("-proc:only", "error: no source files or class names\n"),
        ("-Akey=value", "error: no source files\n"),
        ("-nowarn", "error: no source files\n"),
    ] {
        let output = merapi(dir.path(), &jdk, &["--mode=javac", flag])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{flag}");
        assert_eq!(text(&output.stderr), expected, "{flag}");
    }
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

const PLACED: [(&str, &str); 4] = [
    (
        "Fields.java",
        "package q;\r\n@org.merapi.testproc.Place public class Fields {\r\n\tstatic Object first = new Object();\r\n\tint a =\r\n\t\tInteger.parseInt(\"1\");\r\n\tString été = \"\u{1F600}\"; long after;\r\n}\r\n",
    ),
    (
        "Plain.java",
        "package q;\n\n@org.merapi.testproc.Place class Plain {\n    int a, b; String c;\n\n}\n",
    ),
    (
        "Shape.java",
        "package q;\n@org.merapi.testproc.Place public record Shape(int a,\n    String... rest) {\n    @org.merapi.testproc.Place record Empty() {\n    }\n}\n",
    ),
    (
        "Body.java",
        "package q;\nclass Body {\n    @org.merapi.testproc.Place\n    int run(int n) {\n        record Pair(int x, String y) {\n            Pair { if (x < 0) throw new IllegalArgumentException(); }\n        }\n        int r = switch (n) {\n            case 0 -> 1;\n            case 1 -> {\n                yield new Pair(n, \"\").x();\n            }\n            default ->\n                n +\n                    2;\n        };\n        switch (r) {\n            case 1 -> System.out.println(\"one\");\n            default -> r++;\n        }\n        return r;\n    }\n}\n",
    ),
];

fn placed(
    dir: &Path,
    jdk: &merapi_testkit::Jdk,
    processors: &Path,
    javac: bool,
    args: &[&str],
) -> Output {
    let mut command = if javac {
        let mut command = Command::new(jdk.javac());
        command.current_dir(dir).env_remove("CLASSPATH");
        command
    } else {
        merapi(dir, jdk, &["--mode=javac"])
    };
    for package in ["code", "jvm", "processing", "tree", "util"] {
        command.arg(format!(
            "-J--add-opens=jdk.compiler/com.sun.tools.javac.{package}=ALL-UNNAMED"
        ));
    }
    command
        .args(["-encoding", "UTF-8", "-cp"])
        .arg(processors)
        .arg("-processorpath")
        .arg(processors)
        .args(["-processor", "org.merapi.testproc.PlaceProcessor"])
        .args(args)
        .output()
        .unwrap()
}

fn without_jvm_warnings(bytes: &[u8]) -> String {
    text(bytes)
        .lines()
        .filter(|line| !line.starts_with("WARNING: "))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn placed_members_keep_javacs_positions_and_outputs() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let src = dir.path().join("src/q");
    std::fs::create_dir_all(&src).unwrap();
    let mut files = Vec::new();
    for (name, text) in PLACED {
        std::fs::write(src.join(name), text).unwrap();
        files.push(format!("src/q/{name}"));
    }
    let mut args = vec!["--mode=merapi", "-d", "out-native"];
    args.extend(files.iter().map(String::as_str));
    let output = placed(dir.path(), &jdk, &processors, false, &args);
    check(&output);
    let stderr = text(&output.stderr);
    assert!(!stderr.contains("javac compiles"), "{stderr}");
    for options in [
        &[][..],
        &["-g"],
        &["-g:none"],
        &["-parameters", "-Xlint:deprecation"],
    ] {
        let mut outputs = Vec::new();
        for (javac, out) in [(true, "out-javac"), (false, "out-merapi")] {
            let _ = std::fs::remove_dir_all(dir.path().join(out));
            let mut args = vec!["-d", out];
            args.extend(options);
            args.extend(files.iter().map(String::as_str));
            let output = placed(dir.path(), &jdk, &processors, javac, &args);
            check(&output);
            let base = dir.path().join(out);
            let mut classes = Vec::new();
            class_bytes(&base, &base, &mut classes);
            classes.sort();
            outputs.push((without_jvm_warnings(&output.stderr), classes));
        }
        let (expected, actual) = (&outputs[0], &outputs[1]);
        assert_eq!(expected.0, actual.0, "{options:?}");
        assert_eq!(
            expected.1.iter().map(|c| &c.0).collect::<Vec<_>>(),
            actual.1.iter().map(|c| &c.0).collect::<Vec<_>>(),
        );
        for (expected, actual) in expected.1.iter().zip(&actual.1) {
            assert!(expected.1 == actual.1, "{options:?} {}", expected.0);
        }
        let plain = &actual.1.iter().find(|c| c.0.ends_with("Plain.class"));
        let bytes = &plain.unwrap().1;
        assert!(bytes.windows(12).any(|w| w == b"INTERCEPTED!"));
        assert!(actual.0.contains("warning: intercepted q.Plain\n"));
    }
    let run = |javac| {
        let args = ["-Werror", "-d", "out-werror", "src/q/Plain.java"];
        let output = placed(dir.path(), &jdk, &processors, javac, &args);
        (output.status.code(), without_jvm_warnings(&output.stderr))
    };
    let expected = run(true);
    assert_eq!(expected.0, Some(1), "{}", expected.1);
    assert_eq!(expected, run(false));
}

#[test]
fn placed_members_report_the_diagnostics_of_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    std::fs::write(
        dir.path().join("src/p/Bad.java"),
        "package p;\n@org.merapi.testproc.Place class Bad {\n    int ok;\n\n}\n\
         @org.merapi.testproc.Place record Old(@Deprecated int a) {}\n\
         @Deprecated class Gone {}\n",
    )
    .unwrap();
    let run = |javac| {
        let args = ["-Xlint:deprecation", "-d", "out-bad", "src/p/Bad.java"];
        let output = placed(dir.path(), &jdk, &processors, javac, &args);
        (output.status.code(), without_jvm_warnings(&output.stderr))
    };
    let expected = run(true);
    assert_eq!(expected.0, Some(1), "{}", expected.1);
    assert_eq!(expected, run(false));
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

fn join_class_path(paths: &[&Path]) -> String {
    std::env::join_paths(paths.iter().map(|path| path.as_os_str()))
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

fn split_times(stderr: &[u8]) -> (Vec<String>, String) {
    let text = text(stderr);
    let (times, rest): (Vec<&str>, Vec<&str>) =
        text.lines().partition(|l| l.starts_with("[merapi times]"));
    (
        times.into_iter().map(str::to_string).collect(),
        rest.iter().map(|l| format!("{l}\n")).collect(),
    )
}

fn without_tag_elements(text: &str) -> String {
    text.lines()
        .filter(|line| !line.contains("tag elements "))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn probe_init_lookup_matches_javac_on_the_class_path() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    let deps_src = root.join("deps-src");
    let deps = root.join("deps");
    std::fs::create_dir_all(deps_src.join("dep")).unwrap();
    std::fs::write(
        deps_src.join("dep/Type.java"),
        "package dep;\npublic class Type {\n    public void base() {}\n    public static class Inner {}\n}\n",
    )
    .unwrap();
    std::fs::write(
        deps_src.join("dep/Other.java"),
        "package dep;\npublic class Other {}\n",
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&deps)
        .arg(deps_src.join("dep/Type.java"))
        .arg(deps_src.join("dep/Other.java"))
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::write(deps.join("dep/Bad.class"), b"not a class file").unwrap();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let class_path = join_class_path(&[&deps, &processors]);
    struct Case {
        lookup: &'static str,
        found: &'static str,
        extra: &'static [&'static str],
        processing: bool,
    }
    let cases = [
        Case {
            lookup: "dep.Type",
            found: "true",
            extra: &[],
            processing: false,
        },
        Case {
            lookup: "dep.Type.Inner",
            found: "true",
            extra: &[],
            processing: false,
        },
        Case {
            lookup: "dep.Missing",
            found: "false",
            extra: &[],
            processing: false,
        },
        Case {
            lookup: "java.lang.String",
            found: "true",
            extra: &[],
            processing: false,
        },
        Case {
            lookup: "java.util.Map.Entry",
            found: "true",
            extra: &[],
            processing: false,
        },
        Case {
            lookup: "dep.Type$Inner",
            found: "false",
            extra: &[],
            processing: false,
        },
        Case {
            lookup: "dep.Bad",
            found: "false",
            extra: &[],
            processing: false,
        },
        Case {
            lookup: "dep.Type",
            found: "true",
            extra: &["-sourcepath", "src"],
            processing: false,
        },
        Case {
            lookup: "dep.Type",
            found: "true",
            extra: &["-source", "8", "-target", "8", "-Xlint:-options"],
            processing: false,
        },
        Case {
            lookup: "p.A",
            found: "true",
            extra: &[],
            processing: true,
        },
    ];
    for (index, case) in cases.iter().enumerate() {
        let lookup = format!("-Atag.lookup={}", case.lookup);
        let javac_out = format!("javac-out-{index}");
        let merapi_out = format!("merapi-out-{index}");
        let expected = Command::new(jdk.javac())
            .current_dir(root)
            .arg("-proc:only")
            .arg("-d")
            .arg(&javac_out)
            .arg("-processorpath")
            .arg(&processors)
            .arg("-cp")
            .arg(&class_path)
            .arg("-processor")
            .arg("org.merapi.testproc.TagProcessor")
            .arg(&lookup)
            .args(case.extra)
            .arg("src/p/A.java")
            .output()
            .unwrap();
        let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
            .arg("-proc:full")
            .arg("-d")
            .arg(&merapi_out)
            .arg("-processorpath")
            .arg(&processors)
            .arg("-cp")
            .arg(&class_path)
            .arg("-processor")
            .arg("org.merapi.testproc.TagProcessor")
            .arg(&lookup)
            .args(case.extra)
            .arg("src/p/A.java")
            .output()
            .unwrap();
        let (times, rest) = split_times(&actual.stderr);
        assert_eq!(
            text(&expected.stderr),
            rest,
            "{}: {}",
            case.lookup,
            text(&actual.stderr)
        );
        assert_eq!(
            expected.status.code(),
            actual.status.code(),
            "{}",
            case.lookup
        );
        assert!(
            rest.contains(&format!("tag lookup {} {}", case.lookup, case.found)),
            "{}: {rest}",
            case.lookup
        );
        assert!(
            times.iter().any(|t| t.contains(" probe ")),
            "{}: {times:?}",
            case.lookup
        );
        let has_processing = times.iter().any(|t| t.contains(" processing "));
        assert_eq!(
            has_processing, case.processing,
            "{}: {times:?}",
            case.lookup
        );
    }
}

#[test]
fn probe_init_package_and_inspect_match_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let deps_src = root.join("pkg-src");
    let deps = root.join("pkg-deps");
    std::fs::create_dir_all(deps_src.join("dep")).unwrap();
    std::fs::write(
        deps_src.join("dep/Type.java"),
        "package dep;\npublic class Type {\n    public void base() {}\n    public static class Inner {}\n}\n",
    )
    .unwrap();
    std::fs::write(
        deps_src.join("dep/Other.java"),
        "package dep;\npublic class Other {}\n",
    )
    .unwrap();
    std::fs::write(
        deps_src.join("dep/package-info.java"),
        "@Deprecated\npackage dep;\n",
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&deps)
        .arg(deps_src.join("dep/Type.java"))
        .arg(deps_src.join("dep/Other.java"))
        .arg(deps_src.join("dep/package-info.java"))
        .status()
        .unwrap();
    assert!(status.success());
    let jar = root.join("pkg-deps.jar");
    let status = Command::new(jdk.tool("jar"))
        .current_dir(root)
        .arg("cf")
        .arg(&jar)
        .arg("-C")
        .arg(&deps)
        .arg(".")
        .status()
        .unwrap();
    assert!(status.success());
    for (index, class_path) in [deps.display().to_string(), jar.display().to_string()]
        .into_iter()
        .enumerate()
    {
        let javac_out = format!("javac-pkg-{index}");
        let merapi_out = format!("merapi-pkg-{index}");
        let expected = Command::new(jdk.javac())
            .current_dir(root)
            .arg("-proc:only")
            .arg("-d")
            .arg(&javac_out)
            .arg("-processorpath")
            .arg(&processors)
            .arg("-cp")
            .arg(&class_path)
            .arg("-processor")
            .arg("org.merapi.testproc.TagProcessor")
            .arg("-Atag.inspect=dep.Type")
            .arg("-Atag.package=dep")
            .arg("src/p/A.java")
            .output()
            .unwrap();
        let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
            .arg("-proc:full")
            .arg("-d")
            .arg(&merapi_out)
            .arg("-processorpath")
            .arg(&processors)
            .arg("-cp")
            .arg(&class_path)
            .arg("-processor")
            .arg("org.merapi.testproc.TagProcessor")
            .arg("-Atag.inspect=dep.Type")
            .arg("-Atag.package=dep")
            .arg("src/p/A.java")
            .output()
            .unwrap();
        let (times, rest) = split_times(&actual.stderr);
        assert_eq!(
            text(&expected.stderr),
            rest,
            "{class_path}: {}",
            text(&actual.stderr)
        );
        assert_eq!(expected.status.code(), actual.status.code(), "{class_path}");
        assert!(rest.contains("tag inspect dep.Type dep.Type ["), "{rest}");
        assert!(rest.contains("tag package dep dep ["), "{rest}");
        assert!(rest.contains("Other") && rest.contains("Type"), "{rest}");
        assert!(times.iter().any(|t| t.contains(" probe ")), "{times:?}");
        assert!(
            times.iter().all(|t| !t.contains(" processing ")),
            "{times:?}"
        );
    }
}

#[test]
fn probe_init_class_path_sources_match_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let class_src = root.join("class-src/dep");
    let classes = root.join("class-deps");
    let source_src = root.join("source-dir/dep");
    std::fs::create_dir_all(&class_src).unwrap();
    std::fs::create_dir_all(classes.join("dep")).unwrap();
    std::fs::create_dir_all(&source_src).unwrap();
    std::fs::write(
        class_src.join("Mixed.java"),
        "package dep;\npublic class Mixed {\n    public void cls() {}\n}\n",
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&classes)
        .arg(class_src.join("Mixed.java"))
        .status()
        .unwrap();
    assert!(status.success());
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(
        source_src.join("Mixed.java"),
        "package dep;\npublic class Mixed {\n    public void src() {}\n}\n",
    )
    .unwrap();
    std::fs::write(
        source_src.join("SrcType.java"),
        "package dep;\npublic class SrcType {\n    public void src() {}\n}\n",
    )
    .unwrap();
    let source_dir = root.join("source-dir");
    let class_path = join_class_path(&[&source_dir, &classes]);
    for lookup in ["dep.Mixed", "dep.SrcType"] {
        let inspect = format!("-Atag.inspect={lookup}");
        let expected = Command::new(jdk.javac())
            .current_dir(root)
            .arg("-proc:only")
            .arg("-implicit:none")
            .arg("-d")
            .arg("javac-source-out")
            .arg("-processorpath")
            .arg(&processors)
            .arg("-cp")
            .arg(&class_path)
            .arg("-processor")
            .arg("org.merapi.testproc.TagProcessor")
            .arg(&inspect)
            .arg("src/p/A.java")
            .output()
            .unwrap();
        let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
            .arg("-proc:full")
            .arg("-d")
            .arg("merapi-source-out")
            .arg("-processorpath")
            .arg(&processors)
            .arg("-cp")
            .arg(&class_path)
            .arg("-processor")
            .arg("org.merapi.testproc.TagProcessor")
            .arg(&inspect)
            .arg("src/p/A.java")
            .output()
            .unwrap();
        let (_, rest) = split_times(&actual.stderr);
        assert_eq!(
            text(&expected.stderr),
            rest,
            "{lookup}: {}",
            text(&actual.stderr)
        );
        assert_eq!(expected.status.code(), actual.status.code(), "{lookup}");
        assert!(
            rest.contains(&format!("tag inspect {lookup} {lookup} [<init>,src]")),
            "{lookup}: {rest}"
        );
    }
}

#[test]
fn probe_multi_release_jars_match_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let base_src = root.join("mr-base/dep");
    let base_cls = root.join("mr-base-cls");
    let v9_src = root.join("mr-v9/dep");
    let v9_cls = root.join("mr-v9-cls");
    let v17_src = root.join("mr-v17/dep");
    let v17_cls = root.join("mr-v17-cls");
    let v21_src = root.join("mr-v21/dep");
    let v21_cls = root.join("mr-v21-cls");
    let versions = root.join("mr-versions");
    for dir in [&base_src, &v9_src, &v17_src, &v21_src] {
        std::fs::create_dir_all(dir).unwrap();
    }
    for (path, body) in [
        (base_src.join("Type.java"), "base"),
        (v9_src.join("Type.java"), "v9"),
        (v17_src.join("Type.java"), "v17"),
        (v21_src.join("Type.java"), "v21"),
    ] {
        std::fs::write(
            path,
            format!("package dep;\npublic class Type {{\n    public void {body}() {{}}\n}}\n"),
        )
        .unwrap();
    }
    for (release, src, cls) in [
        ("8", base_src.join("Type.java"), &base_cls),
        ("9", v9_src.join("Type.java"), &v9_cls),
        ("17", v17_src.join("Type.java"), &v17_cls),
        ("21", v21_src.join("Type.java"), &v21_cls),
    ] {
        let output = Command::new(jdk.javac())
            .args(["--release", release, "-d"])
            .arg(cls)
            .arg(src)
            .output()
            .unwrap();
        assert!(output.status.success());
        if release != "8" {
            let dst = versions.join(format!("META-INF/versions/{release}/dep/Type.class"));
            std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
            std::fs::copy(cls.join("dep/Type.class"), &dst).unwrap();
        }
    }
    let manifest = root.join("mr-manifest.txt");
    std::fs::write(&manifest, "Manifest-Version: 1.0\nMulti-Release: true\n\n").unwrap();
    let jar = root.join("mr.jar");
    let status = Command::new(jdk.tool("jar"))
        .arg("cfm")
        .arg(&jar)
        .arg(&manifest)
        .arg("-C")
        .arg(&versions)
        .arg(".")
        .arg("-C")
        .arg(&base_cls)
        .arg(".")
        .status()
        .unwrap();
    assert!(status.success());
    let zip = root.join("mr.zip");
    let upper = root.join("mr-upper.JAR");
    std::fs::copy(&jar, &zip).unwrap();
    std::fs::copy(&jar, &upper).unwrap();
    for (archive, expected_mr) in [(&jar, true), (&zip, false), (&upper, false)] {
        for (extra, expected) in [
            (&[][..], if expected_mr { "v21" } else { "base" }),
            (
                &["-source", "17", "-target", "17"][..],
                if expected_mr { "v17" } else { "base" },
            ),
            (
                &["--release", "17"][..],
                if expected_mr { "v17" } else { "base" },
            ),
        ] {
            let expected_out = Command::new(jdk.javac())
                .current_dir(root)
                .arg("-proc:only")
                .arg("-d")
                .arg("javac-mr-out")
                .arg("-processorpath")
                .arg(&processors)
                .arg("-cp")
                .arg(archive)
                .arg("-processor")
                .arg("org.merapi.testproc.TagProcessor")
                .arg("-Atag.inspect=dep.Type")
                .args(extra)
                .arg("src/p/A.java")
                .output()
                .unwrap();
            let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
                .arg("-proc:full")
                .arg("-d")
                .arg("merapi-mr-out")
                .arg("-processorpath")
                .arg(&processors)
                .arg("-cp")
                .arg(archive)
                .arg("-processor")
                .arg("org.merapi.testproc.TagProcessor")
                .arg("-Atag.inspect=dep.Type")
                .args(extra)
                .arg("src/p/A.java")
                .output()
                .unwrap();
            let (times, rest) = split_times(&actual.stderr);
            assert_eq!(
                text(&expected_out.stderr),
                rest,
                "{archive:?} {extra:?}: {}",
                text(&actual.stderr)
            );
            assert_eq!(
                expected_out.status.code(),
                actual.status.code(),
                "{archive:?} {extra:?}"
            );
            assert!(
                rest.contains(&format!(
                    "tag inspect dep.Type dep.Type [<init>,{expected}]"
                )),
                "{archive:?} {extra:?}: {rest}"
            );
            assert!(times.iter().any(|t| t.contains(" probe ")), "{times:?}");
            assert!(
                times.iter().all(|t| !t.contains(" processing ")),
                "{times:?}"
            );
        }
    }
}

#[test]
fn probe_installs_fast_elements_in_the_forked_host() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let dep_src = root.join("gate-src/dep");
    let dep_cls = root.join("gate-deps");
    std::fs::create_dir_all(&dep_src).unwrap();
    std::fs::write(
        dep_src.join("Type.java"),
        "package dep;\npublic class Type {}\n",
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&dep_cls)
        .arg(dep_src.join("Type.java"))
        .status()
        .unwrap();
    assert!(status.success());
    let class_path = join_class_path(&[&dep_cls, &processors]);
    let output = merapi(root, &jdk, &["--mode=javac", "--times"])
        .arg("-proc:full")
        .arg("--release")
        .arg("17")
        .arg("-d")
        .arg("gate-out")
        .arg("-processorpath")
        .arg(&processors)
        .arg("-cp")
        .arg(&class_path)
        .arg("-processor")
        .arg("org.merapi.testproc.TagProcessor")
        .arg("-Atag.lookup=dep.Type")
        .arg("-Atag.elements")
        .arg("src/p/A.java")
        .output()
        .unwrap();
    let stderr = text(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains("tag elements org.merapi.bridge.Host$FastElements true"),
        "FastElements was not installed in the forked host: {stderr}"
    );
    assert!(stderr.contains("tag lookup dep.Type true"), "{stderr}");
    assert!(!stderr.contains("mutated reflectively"), "{stderr}");
    assert!(!stderr.contains("Final field"), "{stderr}");
    let times: Vec<&str> = stderr
        .lines()
        .filter(|l| l.starts_with("[merapi times]"))
        .collect();
    assert!(times.iter().any(|t| t.contains(" probe ")), "{times:?}");
    assert!(
        times.iter().all(|t| !t.contains(" processing ")),
        "{times:?}"
    );
}

#[test]
fn probe_ignores_classpath_packages_owned_by_platform_modules() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let foo_src = root.join("platform-src/javax/swing");
    std::fs::create_dir_all(&foo_src).unwrap();
    std::fs::write(
        foo_src.join("Foo.java"),
        "package javax.swing;\npublic class Foo {}\n",
    )
    .unwrap();
    let foo_cls = root.join("platform-deps");
    let output = Command::new(jdk.javac())
        .args(["--release", "8", "-Xlint:-options", "-d"])
        .arg(&foo_cls)
        .arg(foo_src.join("Foo.java"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    let jar = root.join("platform.jar");
    let status = Command::new(jdk.tool("jar"))
        .arg("cf")
        .arg(&jar)
        .arg("-C")
        .arg(&foo_cls)
        .arg(".")
        .status()
        .unwrap();
    assert!(status.success());
    let class_path = join_class_path(&[&jar, &processors]);
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .arg("-proc:only")
        .arg("-d")
        .arg("javac-platform-out")
        .arg("-processorpath")
        .arg(&processors)
        .arg("-cp")
        .arg(&class_path)
        .arg("-processor")
        .arg("org.merapi.testproc.TagProcessor")
        .arg("-Atag.lookup=javax.swing.Foo")
        .arg("-Atag.package=javax.swing")
        .arg("src/p/A.java")
        .output()
        .unwrap();
    let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
        .arg("-proc:full")
        .arg("-d")
        .arg("merapi-platform-out")
        .arg("-processorpath")
        .arg(&processors)
        .arg("-cp")
        .arg(&class_path)
        .arg("-processor")
        .arg("org.merapi.testproc.TagProcessor")
        .arg("-Atag.lookup=javax.swing.Foo")
        .arg("-Atag.package=javax.swing")
        .arg("src/p/A.java")
        .output()
        .unwrap();
    let (times, rest) = split_times(&actual.stderr);
    assert_eq!(text(&expected.stderr), rest, "{}", text(&actual.stderr));
    assert_eq!(expected.status.code(), actual.status.code());
    assert!(rest.contains("tag lookup javax.swing.Foo false"), "{rest}");
    assert!(
        rest.contains("tag package javax.swing javax.swing ["),
        "{rest}"
    );
    assert!(times.iter().any(|t| t.contains(" probe ")), "{times:?}");
    assert!(
        times.iter().all(|t| !t.contains(" processing ")),
        "{times:?}"
    );
}

#[test]
fn probe_default_package_root_nested_lookup_matches_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/Root.java"),
        "public class Root {\n    public static class Inner {}\n}\n",
    )
    .unwrap();
    for lookup in ["Root", "Root.Inner"] {
        let option = format!("-Atag.lookup={lookup}");
        let expected = Command::new(jdk.javac())
            .current_dir(root)
            .arg("-proc:only")
            .arg("-d")
            .arg("javac-root-out")
            .arg("-processorpath")
            .arg(&processors)
            .arg("-cp")
            .arg(&processors)
            .arg("-processor")
            .arg("org.merapi.testproc.TagProcessor")
            .arg(&option)
            .arg("src/Root.java")
            .output()
            .unwrap();
        let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
            .arg("-proc:full")
            .arg("-d")
            .arg("merapi-root-out")
            .arg("-processorpath")
            .arg(&processors)
            .arg("-cp")
            .arg(&processors)
            .arg("-processor")
            .arg("org.merapi.testproc.TagProcessor")
            .arg(&option)
            .arg("src/Root.java")
            .output()
            .unwrap();
        let (times, rest) = split_times(&actual.stderr);
        assert_eq!(
            text(&expected.stderr),
            rest,
            "{lookup}: {}",
            text(&actual.stderr)
        );
        assert_eq!(expected.status.code(), actual.status.code(), "{lookup}");
        assert!(
            rest.contains(&format!("tag lookup {lookup} true")),
            "{lookup}: {rest}"
        );
        assert!(
            times.iter().any(|t| t.contains(" probe ")),
            "{lookup}: {times:?}"
        );
        assert!(
            times.iter().any(|t| t.contains(" processing ")),
            "{lookup}: {times:?}"
        );
    }
}

fn compile_test_source(
    root: &Path,
    jdk: &merapi_testkit::Jdk,
    label: &str,
    file: &str,
    source: &str,
) -> PathBuf {
    let src = root.join(label).join("src").join(file);
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    std::fs::write(&src, source).unwrap();
    let classes = root.join(label).join("classes");
    std::fs::create_dir_all(&classes).unwrap();
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&classes)
        .arg(&src)
        .status()
        .unwrap();
    assert!(status.success());
    classes
}

fn jar_test_classes(
    root: &Path,
    jdk: &merapi_testkit::Jdk,
    label: &str,
    classes: &Path,
) -> PathBuf {
    let jar = root.join(format!("{label}.jar"));
    let status = Command::new(jdk.tool("jar"))
        .arg("cf")
        .arg(&jar)
        .arg("-C")
        .arg(classes)
        .arg(".")
        .status()
        .unwrap();
    assert!(status.success());
    jar
}

fn run_probe(
    root: &Path,
    jdk: &merapi_testkit::Jdk,
    processors: &Path,
    class_path: &str,
    name: &str,
    args: &[String],
) -> (Vec<String>, String) {
    let out = root.join(format!("merapi-{name}-out"));
    let mut command = merapi(root, jdk, &["--mode=javac", "--times"]);
    command
        .arg("-proc:full")
        .arg("-d")
        .arg(&out)
        .arg("-processorpath")
        .arg(processors)
        .arg("-cp")
        .arg(class_path)
        .arg("-processor")
        .arg("org.merapi.testproc.TagProcessor");
    for arg in args {
        command.arg(arg);
    }
    let actual = command.arg("src/p/A.java").output().unwrap();
    assert!(actual.status.success(), "{name}: {}", text(&actual.stderr));
    let (times, rest) = split_times(&actual.stderr);
    assert!(
        times.iter().any(|t| t.contains(" probe ")),
        "{name}: {times:?}"
    );
    assert!(
        times.iter().all(|t| !t.contains(" processing ")),
        "{name}: {times:?}"
    );
    assert!(out.join("p/A.class").is_file(), "{name}");
    (times, rest)
}

fn run_copy_lookup_probe(
    root: &Path,
    jdk: &merapi_testkit::Jdk,
    processors: &Path,
    class_path: &str,
    target: &Path,
    from: &Path,
    name: &str,
) {
    let args = vec![
        "-Atag.lookup=dep.Type".to_string(),
        format!("-Atag.copyFrom={}", from.display()),
        format!("-Atag.copyTo={}", target.display()),
        "-Atag.lookupAfter=dep.Type".to_string(),
    ];
    let (_, rest) = run_probe(root, jdk, processors, class_path, name, &args);
    assert!(rest.contains("tag lookup dep.Type false"), "{name}: {rest}");
    assert!(rest.contains("tag lookup dep.Type true"), "{name}: {rest}");
}

#[test]
fn probe_sees_classpath_entries_created_during_init() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let classes = compile_test_source(
        root,
        &jdk,
        "created",
        "dep/Type.java",
        "package dep;\npublic class Type {\n}\n",
    );
    let source_jar = jar_test_classes(root, &jdk, "created", &classes);
    let class_file = classes.join("dep").join("Type.class");
    let directory_entry = root.join("future-deps");
    let _ = std::fs::remove_dir_all(&directory_entry);
    let class_path = join_class_path(&[directory_entry.as_path(), processors.as_path()]);
    run_copy_lookup_probe(
        root,
        &jdk,
        &processors,
        &class_path,
        &directory_entry.join("dep").join("Type.class"),
        &class_file,
        "created-directory",
    );
    let jar_entry = root.join("future.jar");
    let _ = std::fs::remove_file(&jar_entry);
    let class_path = join_class_path(&[jar_entry.as_path(), processors.as_path()]);
    run_copy_lookup_probe(
        root,
        &jdk,
        &processors,
        &class_path,
        &jar_entry,
        &source_jar,
        "created-jar",
    );
}

#[test]
fn probe_invalidates_classpath_jars_modified_during_init() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let before_classes = compile_test_source(
        root,
        &jdk,
        "before",
        "dep/Other.java",
        "package dep;\npublic class Other {\n}\n",
    );
    let after_classes = compile_test_source(
        root,
        &jdk,
        "after",
        "dep/Type.java",
        "package dep;\npublic class Type {\n}\n",
    );
    let before_jar = jar_test_classes(root, &jdk, "before", &before_classes);
    let after_jar = jar_test_classes(root, &jdk, "after", &after_classes);
    let before_bytes = std::fs::read(&before_jar).unwrap();
    let small_dir = root.join("small-jars");
    std::fs::create_dir_all(&small_dir).unwrap();
    let small_target = small_dir.join("target.jar");
    std::fs::write(&small_target, &before_bytes).unwrap();
    let small_path = join_class_path(&[small_target.as_path(), processors.as_path()]);
    run_copy_lookup_probe(
        root,
        &jdk,
        &processors,
        &small_path,
        &small_target,
        &after_jar,
        "small-jar",
    );
    let many_dir = root.join("many-jars");
    let many_rel = Path::new("many-jars");
    std::fs::create_dir_all(&many_dir).unwrap();
    let mut relative_paths: Vec<PathBuf> = Vec::with_capacity(513);
    for i in 0..512 {
        let name = format!("pad{i:03}.jar");
        std::fs::write(many_dir.join(&name), &before_bytes).unwrap();
        relative_paths.push(many_rel.join(&name));
    }
    let many_target = many_dir.join("target.jar");
    std::fs::write(&many_target, &before_bytes).unwrap();
    relative_paths.push(many_rel.join("target.jar"));
    let mut class_paths: Vec<&Path> = relative_paths.iter().map(|path| path.as_path()).collect();
    class_paths.push(processors.as_path());
    let many_path = join_class_path(&class_paths);
    run_copy_lookup_probe(
        root,
        &jdk,
        &processors,
        &many_path,
        &many_target,
        &after_jar,
        "many-jars",
    );
}

#[cfg(unix)]
fn equalize_ctime(first: &Path, second: &Path) {
    use std::os::unix::fs::MetadataExt;
    for _ in 0..100 {
        for path in [first, second] {
            let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
            let stamp = std::fs::FileTimes::new()
                .set_accessed(std::time::SystemTime::UNIX_EPOCH)
                .set_modified(std::time::SystemTime::UNIX_EPOCH);
            file.set_times(stamp).unwrap();
        }
        let a = std::fs::metadata(first).unwrap();
        let b = std::fs::metadata(second).unwrap();
        if a.ctime() == b.ctime() && a.ctime_nsec() == b.ctime_nsec() {
            return;
        }
    }
}

#[cfg(unix)]
#[test]
fn probe_invalidates_symlinked_classpath_during_init() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let classes_a = compile_test_source(
        root,
        &jdk,
        "link-a",
        "dep/A.java",
        "package dep;\npublic class A {\n}\n",
    );
    let classes_b = compile_test_source(
        root,
        &jdk,
        "link-b",
        "dep/B.java",
        "package dep;\npublic class B {\n}\n",
    );
    let jar_a = jar_test_classes(root, &jdk, "link-a", &classes_a);
    let jar_b = jar_test_classes(root, &jdk, "link-b", &classes_b);
    equalize_ctime(&jar_a, &jar_b);
    let link = root.join("current.jar");
    std::os::unix::fs::symlink(jar_a.file_name().unwrap(), &link).unwrap();
    let class_path = join_class_path(&[link.as_path(), processors.as_path()]);
    let args = vec![
        "-Atag.lookup=dep.A".to_string(),
        format!("-Atag.linkPath={}", link.display()),
        format!(
            "-Atag.linkTarget={}",
            jar_b.file_name().unwrap().to_string_lossy()
        ),
        "-Atag.lookupAfter=dep.B".to_string(),
    ];
    let (_, rest) = run_probe(root, &jdk, &processors, &class_path, "link-file", &args);
    assert!(rest.contains("tag lookup dep.A true"), "{rest}");
    assert!(rest.contains("tag lookup dep.B true"), "{rest}");
    let dir_a = root.join("link-dir-a");
    let dir_b = root.join("link-dir-b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    let dir_jar_a = dir_a.join("A.jar");
    let dir_jar_b = dir_b.join("A.jar");
    std::fs::copy(&jar_a, &dir_jar_a).unwrap();
    std::fs::copy(&jar_b, &dir_jar_b).unwrap();
    equalize_ctime(&dir_jar_a, &dir_jar_b);
    let dir_link = root.join("link-dir");
    std::os::unix::fs::symlink("link-dir-a", &dir_link).unwrap();
    let class_path = join_class_path(&[dir_link.join("A.jar").as_path(), processors.as_path()]);
    let args = vec![
        "-Atag.lookup=dep.A".to_string(),
        format!("-Atag.linkPath={}", dir_link.display()),
        "-Atag.linkTarget=link-dir-b".to_string(),
        "-Atag.lookupAfter=dep.B".to_string(),
    ];
    let (_, rest) = run_probe(root, &jdk, &processors, &class_path, "link-dir", &args);
    assert!(rest.contains("tag lookup dep.A true"), "{rest}");
    assert!(rest.contains("tag lookup dep.B true"), "{rest}");
}

fn set_file_time(path: &Path, seconds: u64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    let stamp = std::fs::FileTimes::new()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds));
    file.set_times(stamp).unwrap();
}

#[test]
fn probe_sourcepath_plexus_options_match_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/B.java"),
        "package p;\npublic class B {\n    private final String s = \"value\";\n    public String get() { return s; }\n}\n",
    )
    .unwrap();
    let deps = compile_test_source(
        root,
        &jdk,
        "sp-deps",
        "dep/Type.java",
        "package dep;\npublic class Type {\n    public void base() {}\n}\n",
    );
    let class_path = join_class_path(&[deps.as_path(), processors.as_path()]);
    let args = |label: &str| -> Vec<String> {
        let src_root = root.join("src");
        let generated = root.join(format!("gen-{label}"));
        let source_path = join_class_path(&[src_root.as_path(), generated.as_path()]);
        vec![
            "-d".into(),
            format!("{label}-out"),
            "-classpath".into(),
            class_path.clone(),
            "-g".into(),
            "-parameters".into(),
            "-source".into(),
            "21".into(),
            "-target".into(),
            "21".into(),
            "-Xlint:-options".into(),
            "-encoding".into(),
            "UTF-8".into(),
            "-sourcepath".into(),
            source_path,
            "-s".into(),
            generated.display().to_string(),
            "-proc:full".into(),
            "-XDuseUnsharedTable=true".into(),
            "-processorpath".into(),
            processors.display().to_string(),
            "-processor".into(),
            "org.merapi.testproc.TagProcessor".into(),
            "-Atag.lookup=dep.Missing".into(),
            "-Atag.inspect=dep.Type".into(),
            "-Atag.package=dep".into(),
            "-Atag.elements".into(),
            "src/p/B.java".into(),
        ]
    };
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .args(args("javac"))
        .output()
        .unwrap();
    check(&expected);
    let want = merapi_testkit::oracle::class_shapes(&jdk, &root.join("javac-out")).unwrap();
    for jobs in ["--jobs=1", "--jobs=4"] {
        let label = format!("merapi-{}", &jobs[7..]);
        let actual = merapi(root, &jdk, &["--mode=javac", "--times", jobs])
            .args(args(&label))
            .output()
            .unwrap();
        let (times, rest) = split_times(&actual.stderr);
        assert_eq!(
            without_tag_elements(&text(&expected.stderr)),
            without_tag_elements(&rest),
            "{jobs}: {}",
            text(&actual.stderr)
        );
        assert_eq!(expected.status.code(), actual.status.code(), "{jobs}");
        assert!(
            times.iter().any(|t| t.contains(" probe ")),
            "{jobs}: {times:?}"
        );
        assert!(
            times.iter().all(|t| !t.contains(" processing ")),
            "{jobs}: {times:?}"
        );
        assert!(
            rest.contains("tag elements org.merapi.bridge.Host$FastElements true"),
            "{jobs}: {rest}"
        );
        assert!(
            rest.contains("tag lookup dep.Missing false"),
            "{jobs}: {rest}"
        );
        assert!(
            rest.contains("tag inspect dep.Type dep.Type [<init>,base]"),
            "{jobs}: {rest}"
        );
        assert!(rest.contains("tag package dep dep ["), "{jobs}: {rest}");
        let got =
            merapi_testkit::oracle::class_shapes(&jdk, &root.join(format!("{label}-out"))).unwrap();
        assert_eq!(want, got, "{jobs}");
    }
}

#[test]
fn probe_sourcepath_shadowing_and_priority_match_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let dep_classes = compile_test_source(
        root,
        &jdk,
        "shadow-classes",
        "dep/Type.java",
        "package dep;\npublic class Type {\n    public void cls() {}\n}\n",
    );
    let source = root.join("dep-src/dep/Type.java");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(
        &source,
        "package dep;\npublic class Type {\n    public void src() {}\n}\n",
    )
    .unwrap();
    let class_file = dep_classes.join("dep/Type.class");
    let class_path = join_class_path(&[dep_classes.as_path(), processors.as_path()]);
    let cases: [(&str, u64, u64, Option<&str>, &str); 3] = [
        ("source-newer", 2_000, 1_000, None, "src"),
        ("class-newer", 1_000, 2_000, None, "cls"),
        (
            "prefer-source",
            1_000,
            2_000,
            Some("-Xprefer:source"),
            "src",
        ),
    ];
    for (name, source_time, class_time, extra, method) in cases {
        set_file_time(&source, source_time);
        set_file_time(&class_file, class_time);
        let args = |out: &str, proc: &str| -> Vec<String> {
            let mut args = vec![
                "-proc:".to_string() + proc,
                "-d".into(),
                out.into(),
                "-implicit:none".into(),
                "-classpath".into(),
                class_path.clone(),
                "-sourcepath".into(),
                "dep-src".into(),
                "-processorpath".into(),
                processors.display().to_string(),
                "-processor".into(),
                "org.merapi.testproc.TagProcessor".into(),
                "-Atag.lookup=dep.Type".into(),
                "-Atag.inspect=dep.Type".into(),
                "-Atag.package=dep".into(),
                "src/p/A.java".into(),
            ];
            if let Some(flag) = extra {
                args.push(flag.into());
            }
            args
        };
        let expected = Command::new(jdk.javac())
            .current_dir(root)
            .args(args("javac-shadow", "only"))
            .output()
            .unwrap();
        let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
            .args(args(&format!("merapi-shadow-{name}"), "full"))
            .output()
            .unwrap();
        let (_, rest) = split_times(&actual.stderr);
        assert_eq!(
            text(&expected.stderr),
            rest,
            "{name}: {}",
            text(&actual.stderr)
        );
        assert_eq!(expected.status.code(), actual.status.code(), "{name}");
        assert!(
            rest.contains(&format!("tag inspect dep.Type dep.Type [<init>,{method}]")),
            "{name}: {rest}"
        );
        assert!(rest.contains("tag package dep dep ["), "{name}: {rest}");
    }
}

#[test]
fn probe_sourcepath_ignores_class_files_and_classpath_sources() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let only_classes = compile_test_source(
        root,
        &jdk,
        "only-class",
        "dep/OnlyClass.java",
        "package dep;\npublic class OnlyClass {}\n",
    );
    let sp = root.join("sp");
    std::fs::create_dir_all(sp.join("dep")).unwrap();
    std::fs::copy(
        only_classes.join("dep/OnlyClass.class"),
        sp.join("dep/OnlyClass.class"),
    )
    .unwrap();
    let classpath_src = root.join("classpath-src");
    std::fs::create_dir_all(classpath_src.join("dep")).unwrap();
    std::fs::write(
        classpath_src.join("dep/Ignored.java"),
        "package dep;\npublic class Ignored {}\n",
    )
    .unwrap();
    let class_path = join_class_path(&[classpath_src.as_path(), processors.as_path()]);
    let args = |out: &str| -> Vec<String> {
        vec![
            "-d".into(),
            out.into(),
            "-classpath".into(),
            class_path.clone(),
            "-sourcepath".into(),
            sp.display().to_string(),
            "-proc:full".into(),
            "-XDuseUnsharedTable=true".into(),
            "-processorpath".into(),
            processors.display().to_string(),
            "-processor".into(),
            "org.merapi.testproc.TagProcessor".into(),
            "-Atag.lookup=dep.Ignored".into(),
            "-Atag.inspect=dep.OnlyClass".into(),
            "-Atag.elements".into(),
            "src/p/A.java".into(),
        ]
    };
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .args(args("javac-ignore"))
        .output()
        .unwrap();
    check(&expected);
    let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
        .args(args("merapi-ignore"))
        .output()
        .unwrap();
    let (times, rest) = split_times(&actual.stderr);
    assert_eq!(
        without_tag_elements(&text(&expected.stderr)),
        without_tag_elements(&rest),
        "{}",
        text(&actual.stderr)
    );
    assert_eq!(expected.status.code(), actual.status.code());
    assert!(times.iter().any(|t| t.contains(" probe ")), "{times:?}");
    assert!(
        times.iter().all(|t| !t.contains(" processing ")),
        "{times:?}"
    );
    assert!(
        rest.contains("tag elements org.merapi.bridge.Host$FastElements true"),
        "{rest}"
    );
    assert!(rest.contains("tag inspect dep.OnlyClass null"), "{rest}");
    assert!(rest.contains("tag lookup dep.Ignored false"), "{rest}");
    let want = merapi_testkit::oracle::class_shapes(&jdk, &root.join("javac-ignore")).unwrap();
    let got = merapi_testkit::oracle::class_shapes(&jdk, &root.join("merapi-ignore")).unwrap();
    assert_eq!(want, got);
}

#[test]
fn probe_sourcepath_archive_sources_match_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n}\n",
    )
    .unwrap();
    let jar_src = root.join("jar-src");
    std::fs::create_dir_all(jar_src.join("dep")).unwrap();
    std::fs::write(
        jar_src.join("dep/JarType.java"),
        "package dep;\npublic class JarType {\n    public void jar() {}\n}\n",
    )
    .unwrap();
    let source_jar = root.join("source-path.jar");
    let status = Command::new(jdk.tool("jar"))
        .current_dir(root)
        .args(["cf", "source-path.jar", "-C", "jar-src", "."])
        .status()
        .unwrap();
    assert!(status.success());
    let args = |out: &str| -> Vec<String> {
        vec![
            "-d".into(),
            out.into(),
            "-implicit:none".into(),
            "-classpath".into(),
            processors.display().to_string(),
            "-sourcepath".into(),
            source_jar.display().to_string(),
            "-processorpath".into(),
            processors.display().to_string(),
            "-processor".into(),
            "org.merapi.testproc.TagProcessor".into(),
            "-Atag.lookup=dep.JarType".into(),
            "-Atag.inspect=dep.JarType".into(),
            "src/p/A.java".into(),
        ]
    };
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .arg("-proc:only")
        .args(args("javac-jar"))
        .output()
        .unwrap();
    let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
        .arg("-proc:full")
        .args(args("merapi-jar"))
        .output()
        .unwrap();
    let (_, rest) = split_times(&actual.stderr);
    assert_eq!(text(&expected.stderr), rest, "{}", text(&actual.stderr));
    assert_eq!(expected.status.code(), actual.status.code());
    assert!(
        rest.contains("tag inspect dep.JarType dep.JarType [<init>,jar]"),
        "{rest}"
    );
}

#[test]
fn probe_sourcepath_process_matches_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/B.java"),
        "package p;\nimport org.merapi.testproc.Tag;\n@Tag public class B {\n    int f() { return 1; }\n}\n",
    )
    .unwrap();
    let args = |label: &str| -> Vec<String> {
        let src_root = root.join("src");
        let generated = root.join(format!("gen-{label}"));
        let source_path = join_class_path(&[src_root.as_path(), generated.as_path()]);
        vec![
            "-d".into(),
            format!("{label}-out"),
            "-classpath".into(),
            processors.display().to_string(),
            "-sourcepath".into(),
            source_path,
            "-s".into(),
            generated.display().to_string(),
            "-g".into(),
            "-parameters".into(),
            "-encoding".into(),
            "UTF-8".into(),
            "-proc:full".into(),
            "-XDuseUnsharedTable=true".into(),
            "-processorpath".into(),
            processors.display().to_string(),
            "-processor".into(),
            "org.merapi.testproc.TagProcessor".into(),
            "src/p/B.java".into(),
        ]
    };
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .args(args("javac-proc"))
        .output()
        .unwrap();
    check(&expected);
    let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
        .args(args("merapi-proc"))
        .output()
        .unwrap();
    let (times, rest) = split_times(&actual.stderr);
    assert_eq!(text(&expected.stderr), rest, "{}", text(&actual.stderr));
    assert_eq!(expected.status.code(), actual.status.code());
    assert!(times.iter().any(|t| t.contains(" probe ")), "{times:?}");
    assert!(
        times.iter().any(|t| t.contains(" processing ")),
        "{times:?}"
    );
    let want = merapi_testkit::oracle::class_shapes(&jdk, &root.join("javac-proc-out")).unwrap();
    let got = merapi_testkit::oracle::class_shapes(&jdk, &root.join("merapi-proc-out")).unwrap();
    assert_eq!(want, got);
}

#[test]
fn probe_sourcepath_existing_generated_sources_match_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("src/p/A.java"),
        "package p;\npublic class A {\n    p.gen.Generated g = new p.gen.Generated();\n}\n",
    )
    .unwrap();
    let generated = root.join("gen");
    std::fs::create_dir_all(generated.join("p/gen")).unwrap();
    std::fs::write(
        generated.join("p/gen/Generated.java"),
        "package p.gen;\npublic class Generated {\n    public int value() { return 1; }\n}\n",
    )
    .unwrap();
    let args = |label: &str| -> Vec<String> {
        let src_root = root.join("src");
        let source_path = join_class_path(&[src_root.as_path(), generated.as_path()]);
        vec![
            "-d".into(),
            format!("{label}-out"),
            "-classpath".into(),
            processors.display().to_string(),
            "-sourcepath".into(),
            source_path,
            "-s".into(),
            generated.display().to_string(),
            "-proc:full".into(),
            "-implicit:none".into(),
            "-processorpath".into(),
            processors.display().to_string(),
            "-processor".into(),
            "org.merapi.testproc.TagProcessor".into(),
            "-Atag.lookup=p.gen.Generated".into(),
            "-Atag.inspect=p.gen.Generated".into(),
            "src/p/A.java".into(),
        ]
    };
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .arg("-proc:only")
        .args(args("javac-gen"))
        .output()
        .unwrap();
    check(&expected);
    let actual = merapi(root, &jdk, &["--mode=javac", "--times"])
        .args(args("merapi-gen"))
        .output()
        .unwrap();
    let (_, rest) = split_times(&actual.stderr);
    assert_eq!(text(&expected.stderr), rest, "{}", text(&actual.stderr));
    assert_eq!(expected.status.code(), actual.status.code());
    assert!(rest.contains("tag lookup p.gen.Generated true"), "{rest}");
    assert!(
        rest.contains("tag inspect p.gen.Generated p.gen.Generated [<init>,value]"),
        "{rest}"
    );
}

const JAR_BUILDER: &str = r#"import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.jar.JarEntry;
import java.util.jar.JarOutputStream;

public final class JarBuilder {
    public static void main(String[] args) throws IOException {
        Path jar = Path.of(args[0]);
        String manifestName = args[1];
        String manifestSource = args[2];
        try (JarOutputStream out = new JarOutputStream(Files.newOutputStream(jar))) {
            if (!manifestName.equals("-")) {
                JarEntry entry = new JarEntry(manifestName);
                entry.setTime(1577930646000L);
                out.putNextEntry(entry);
                out.write(Files.readAllBytes(Path.of(manifestSource)));
                out.closeEntry();
            }
            for (int i = 3; i + 1 < args.length; i += 2) {
                JarEntry entry = new JarEntry(args[i]);
                entry.setTime(1577930646000L);
                out.putNextEntry(entry);
                out.write(Files.readAllBytes(Path.of(args[i + 1])));
                out.closeEntry();
            }
        }
    }
}
"#;

const FILE_MANAGER_PROBE: &str = r#"package probe;

import com.sun.tools.javac.processing.JavacProcessingEnvironment;
import com.sun.tools.javac.util.Context;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.EnumSet;
import java.util.List;
import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.ProcessingEnvironment;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.annotation.processing.SupportedOptions;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.TypeElement;
import javax.tools.FileObject;
import javax.tools.JavaFileManager;
import javax.tools.JavaFileObject;
import javax.tools.StandardJavaFileManager;
import javax.tools.StandardLocation;

@SupportedAnnotationTypes("*")
@SupportedOptions({"probe.out", "probe.copyFrom", "probe.switchTo"})
public final class FileManagerProbe extends AbstractProcessor {
    private final StringBuilder out = new StringBuilder();

    private String list(JavaFileManager fm, StandardJavaFileManager sfm,
            JavaFileManager.Location loc, String label) {
        StringBuilder result = new StringBuilder();
        try {
            int index = 0;
            for (JavaFileObject fo : fm.list(loc, "dep",
                    EnumSet.allOf(JavaFileObject.Kind.class), false)) {
                result.append(label).append(' ').append(index++).append(' ')
                        .append(fo.getKind()).append('\n');
                result.append("name=").append(fo.getName()).append('\n');
                result.append("uri=").append(fo.toUri()).append('\n');
                result.append("toString=").append(fo.toString()).append('\n');
                result.append("lastModified=").append(fo.getLastModified()).append('\n');
                result.append("infer=").append(fm.inferBinaryName(loc, fo)).append('\n');
                Path asPath = null;
                try {
                    asPath = sfm.asPath(fo);
                    result.append("asPath=").append(asPath).append('\n');
                } catch (Throwable e) {
                    result.append("asPath=ERR").append('\n');
                }
                if (asPath != null) {
                    try {
                        result.append("pathSize=").append(Files.size(asPath)).append('\n');
                    } catch (Throwable e) {
                        result.append("pathSize=ERR").append('\n');
                    }
                    try {
                        result.append("pathModified=")
                                .append(Files.getLastModifiedTime(asPath).toMillis())
                                .append('\n');
                    } catch (Throwable e) {
                        result.append("pathModified=ERR").append('\n');
                    }
                }
                try {
                    result.append("contains=").append(fm.contains(loc, fo)).append('\n');
                } catch (Throwable e) {
                    result.append("contains=ERR").append('\n');
                }
                Path savedPath = null;
                byte[] savedBytes = null;
                java.nio.file.attribute.FileTime savedTime = null;
                if ("file".equals(fo.toUri().getScheme())) {
                    try {
                        Path candidate = Path.of(fo.toUri());
                        savedBytes = Files.readAllBytes(candidate);
                        savedTime = Files.getLastModifiedTime(candidate);
                        savedPath = candidate;
                    } catch (Throwable e) {
                        savedPath = null;
                    }
                }
                boolean jarEntry = "jar".equals(fo.toUri().getScheme());
                for (String operation : new String[] {"delete", "openOutputStream", "openWriter"}) {
                    if (jarEntry && Runtime.version().feature() < 27) {
                        continue;
                    }
                    try {
                        if (operation.equals("delete")) {
                            result.append("delete=").append(fo.delete()).append('\n');
                        } else if (operation.equals("openOutputStream")) {
                            try (java.io.OutputStream ignored = fo.openOutputStream()) {
                            }
                            result.append("openOutputStream=OK\n");
                        } else {
                            try (java.io.Writer ignored = fo.openWriter()) {
                            }
                            result.append("openWriter=OK\n");
                        }
                    } catch (Throwable e) {
                        result.append(operation).append("=ERR:")
                                .append(e.getClass().getName()).append('\n');
                    }
                }
                if (savedPath != null) {
                    try {
                        Files.write(savedPath, savedBytes);
                        Files.setLastModifiedTime(savedPath, savedTime);
                    } catch (Throwable e) {
                        result.append("restoreERR=").append(e.getClass().getName()).append('\n');
                    }
                }
                String binary = fm.inferBinaryName(loc, fo);
                if (binary != null) {
                    int dot = binary.lastIndexOf('.');
                    String simple = binary.substring(dot + 1);
                    result.append("compat=")
                            .append(fo.isNameCompatible(simple, fo.getKind())).append('\n');
                    if (fo.getKind() == JavaFileObject.Kind.CLASS
                            || fo.getKind() == JavaFileObject.Kind.SOURCE) {
                        JavaFileObject other = null;
                        try {
                            other = fm.getJavaFileForInput(loc, binary, fo.getKind());
                        } catch (Throwable e) {
                        }
                        if (other != null) {
                            result.append("javaFileEquals=").append(fo.equals(other))
                                    .append('\n');
                            result.append("javaFileSame=").append(fm.isSameFile(fo, other))
                                    .append('\n');
                            result.append("javaFileSameReverse=")
                                    .append(fm.isSameFile(other, fo)).append('\n');
                            result.append("javaFileName=").append(other.getName()).append('\n');
                            result.append("javaFileUri=").append(other.toUri()).append('\n');
                        }
                        if (dot >= 0) {
                            String pkg = binary.substring(0, dot);
                            String rel = simple + fo.getKind().extension;
                            try {
                                FileObject resource = sfm.getFileForInput(loc, pkg, rel);
                                if (resource != null) {
                                    result.append("fileSame=")
                                            .append(fm.isSameFile(fo, resource)).append('\n');
                                    result.append("fileName=").append(resource.getName())
                                            .append('\n');
                                } else {
                                    result.append("fileSame=null\n");
                                }
                            } catch (Throwable e) {
                                result.append("fileSame=ERR\n");
                            }
                        }
                    }
                }
            }
        } catch (Throwable e) {
            result.append(label).append(" ERR=").append(e).append('\n');
        }
        return result.toString();
    }

    @Override
    public synchronized void init(ProcessingEnvironment env) {
        super.init(env);
        Context context = ((JavacProcessingEnvironment) env).getContext();
        JavaFileManager fm = context.get(JavaFileManager.class);
        StandardJavaFileManager sfm = (StandardJavaFileManager) fm;
        for (JavaFileManager.Location loc : new JavaFileManager.Location[] {
                StandardLocation.CLASS_PATH, StandardLocation.SOURCE_PATH
        }) {
            out.append("LOCATION ").append(loc).append('\n');
            out.append("has=").append(fm.hasLocation(loc)).append('\n');
            List<Path> paths = new ArrayList<>();
            try {
                Iterable<? extends Path> iterable = sfm.getLocationAsPaths(loc);
                if (iterable != null) {
                    for (Path path : iterable) {
                        paths.add(path);
                    }
                }
            } catch (Throwable e) {
            }
            out.append("paths=").append(paths).append('\n');
            if (!fm.hasLocation(loc)) {
                continue;
            }
            if (loc == StandardLocation.CLASS_PATH) {
                ClassLoader first = fm.getClassLoader(loc);
                ClassLoader second = fm.getClassLoader(loc);
                out.append("loaderSame=").append(first == second).append('\n');
            }
            out.append(list(fm, sfm, loc, "ENTRY"));
            String copy = env.getOptions().get("probe.copyFrom");
            if (copy != null && loc == StandardLocation.CLASS_PATH) {
                Path jar = null;
                for (Path path : paths) {
                    if (path.toString().endsWith(".jar")) {
                        jar = path;
                        break;
                    }
                }
                if (jar != null) {
                    try {
                        Files.copy(Path.of(copy), jar, StandardCopyOption.REPLACE_EXISTING);
                    } catch (Throwable e) {
                        out.append("copyERR=").append(e).append('\n');
                    }
                }
                out.append(list(fm, sfm, loc, "AFTER"));
            }
            String target = env.getOptions().get("probe.switchTo");
            if (target != null && loc == StandardLocation.CLASS_PATH) {
                try {
                    sfm.setLocationFromPaths(StandardLocation.CLASS_PATH,
                            List.of(Path.of(target)));
                } catch (Throwable e) {
                    out.append("switchERR=").append(e).append('\n');
                }
                out.append(list(fm, sfm, loc, "SWITCHED"));
                out.append(list(fm, sfm, loc, "SWITCHED2"));
            }
        }
        try {
            Files.writeString(Path.of(env.getOptions().get("probe.out")), out.toString());
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return SourceVersion.latestSupported();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment roundEnv) {
        return false;
    }
}
"#;

fn compile_probe_tools(root: &Path, jdk: &merapi_testkit::Jdk) -> PathBuf {
    let sources = root.join("probe-tools-src");
    let classes = root.join("probe-tools");
    let probe = sources.join("probe/FileManagerProbe.java");
    let jar_builder = sources.join("JarBuilder.java");
    std::fs::create_dir_all(probe.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&classes).unwrap();
    std::fs::write(&probe, FILE_MANAGER_PROBE).unwrap();
    std::fs::write(&jar_builder, JAR_BUILDER).unwrap();
    let status = Command::new(jdk.javac())
        .args([
            "-source",
            "21",
            "-target",
            "21",
            "-Xlint:-options",
            "-proc:none",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.processing=ALL-UNNAMED",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.util=ALL-UNNAMED",
            "-d",
        ])
        .arg(&classes)
        .arg(&probe)
        .arg(&jar_builder)
        .status()
        .unwrap();
    assert!(status.success(), "cannot compile probe tools");
    classes
}

fn build_jar(
    root: &Path,
    jdk: &merapi_testkit::Jdk,
    classes: &Path,
    name: &str,
    manifest_entry: &str,
    manifest: Option<&str>,
    entries: &[(&str, &Path)],
) -> PathBuf {
    let jar = root.join(name);
    let mut command = Command::new(jdk.java());
    command.arg("-XX:-UsePerfData");
    command
        .current_dir(root)
        .arg("-cp")
        .arg(classes)
        .arg("JarBuilder")
        .arg(&jar);
    let manifest_file = root.join(format!("{name}.manifest"));
    if let Some(text) = manifest {
        std::fs::write(&manifest_file, text).unwrap();
        command.arg(manifest_entry).arg(&manifest_file);
    } else {
        command.arg("-").arg("-");
    }
    for (entry, source) in entries {
        command.arg(entry).arg(source);
    }
    let output = command.output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    jar
}

fn jar_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            jar_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "jar") {
            out.push(path);
        }
    }
}

fn snapshot_jars(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut paths = Vec::new();
    jar_files(root, &mut paths);
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect()
}

fn restore_jars(snapshot: &[(PathBuf, Vec<u8>)]) {
    for (path, bytes) in snapshot {
        std::fs::write(path, bytes).unwrap();
    }
}

struct ClassFiles {
    package: PathBuf,
    files: Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>,
}

impl ClassFiles {
    fn snapshot(package: PathBuf) -> ClassFiles {
        let entries = std::fs::read_dir(&package).unwrap();
        let mut files: Vec<_> = entries
            .map(|entry| {
                let path = entry.unwrap().path();
                let bytes = std::fs::read(&path).unwrap();
                let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
                (path, bytes, modified)
            })
            .collect();
        files.sort();
        ClassFiles { package, files }
    }

    fn restore(&self) {
        std::fs::remove_dir_all(&self.package).unwrap();
        std::fs::create_dir(&self.package).unwrap();
        for (path, bytes, modified) in &self.files {
            let mut file = std::fs::File::create_new(path).unwrap();
            std::io::Write::write_all(&mut file, bytes).unwrap();
            file.set_modified(*modified).unwrap();
        }
    }
}

struct Probe<'a> {
    root: &'a Path,
    jdk: &'a merapi_testkit::Jdk,
    classes: &'a Path,
    jars: &'a [(PathBuf, Vec<u8>)],
    listed: &'a ClassFiles,
}

fn probe_file_manager(
    probe: &Probe<'_>,
    label: &str,
    class_path: &str,
    extra: &[&str],
    reset: Option<(&Path, &Path)>,
) {
    let root = probe.root;
    let jdk = probe.jdk;
    let classes = probe.classes;
    let jars = probe.jars;
    restore_jars(jars);
    probe.listed.restore();
    let source = root.join("src/p/Plain.java");
    let javac_out = root.join(format!("javac-{label}.txt"));
    if let Some((from, to)) = reset {
        std::fs::copy(from, to).unwrap();
    }
    let expected = Command::new(jdk.javac())
        .current_dir(root)
        .arg("-proc:only")
        .arg("-d")
        .arg(format!("out-javac-{label}"))
        .arg("-J--add-exports=jdk.compiler/com.sun.tools.javac.processing=ALL-UNNAMED")
        .arg("-J--add-exports=jdk.compiler/com.sun.tools.javac.util=ALL-UNNAMED")
        .arg("-cp")
        .arg(format!(
            "{}{}{}",
            class_path,
            if cfg!(windows) { ";" } else { ":" },
            classes.display()
        ))
        .arg("-processorpath")
        .arg(classes)
        .arg("-processor")
        .arg("probe.FileManagerProbe")
        .arg(format!("-Aprobe.out={}", javac_out.display()))
        .args(extra)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        expected.status.success(),
        "javac {}: {}",
        label,
        text(&expected.stderr)
    );
    let mut merapi_outputs = Vec::new();
    for jobs in ["--jobs=1", "--jobs=4"] {
        restore_jars(jars);
        probe.listed.restore();
        if let Some((from, to)) = reset {
            std::fs::copy(from, to).unwrap();
        }
        let merapi_out = root.join(format!("merapi-{label}-{}.txt", &jobs[7..]));
        let actual = merapi(root, jdk, &["--mode=javac", jobs, "-proc:only"])
            .arg("-d")
            .arg(format!("out-merapi-{label}-{}", &jobs[7..]))
            .arg("-cp")
            .arg(format!(
                "{}{}{}",
                class_path,
                if cfg!(windows) { ";" } else { ":" },
                classes.display()
            ))
            .arg("-processorpath")
            .arg(classes)
            .arg("-processor")
            .arg("probe.FileManagerProbe")
            .arg(format!("-Aprobe.out={}", merapi_out.display()))
            .args(extra)
            .arg(&source)
            .output()
            .unwrap();
        check(&actual);
        let got = text(&std::fs::read(&merapi_out).unwrap());
        merapi_outputs.push((jobs, got));
    }
    let want = text(&std::fs::read(&javac_out).unwrap());
    for (jobs, got) in merapi_outputs {
        assert_eq!(want, got, "{label} {jobs}");
    }
}

#[test]
fn host_file_manager_matches_javac_objects_order_and_changes() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    let tools = compile_probe_tools(root, &jdk);
    let dep_src = root.join("dep-src/dep");
    std::fs::create_dir_all(&dep_src).unwrap();
    std::fs::write(dep_src.join("A.java"), "package dep;\npublic class A {}\n").unwrap();
    std::fs::write(dep_src.join("B.java"), "package dep;\npublic class B {}\n").unwrap();
    let classes = root.join("classes");
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&classes)
        .arg(dep_src.join("A.java"))
        .arg(dep_src.join("B.java"))
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::write(classes.join("dep/res.txt"), "resource\n").unwrap();
    let class_a = classes.join("dep/A.class");
    let class_b = classes.join("dep/B.class");
    let resource = classes.join("dep/res.txt");
    let source = root.join("dep-src/dep/Src.java");
    std::fs::write(&source, "package dep;\npublic class Src {}\n").unwrap();
    std::fs::write(
        root.join("src/p/Plain.java"),
        "package p;\npublic class Plain {}\n",
    )
    .unwrap();
    let dep_jar = build_jar(
        root,
        &jdk,
        &tools,
        "dep.jar",
        "-",
        None,
        &[
            ("dep/B.class", &class_b),
            ("dep/res.txt", &resource),
            ("dep/A.class", &class_a),
        ],
    );
    let dep2_jar = build_jar(
        root,
        &jdk,
        &tools,
        "dep2.jar",
        "-",
        None,
        &[
            ("dep/NewType.class", &class_b),
            ("dep/Second.class", &class_b),
        ],
    );
    let manifest_cp = build_jar(
        root,
        &jdk,
        &tools,
        "manifestcp.jar",
        "META-INF/MANIFEST.MF",
        Some("Manifest-Version: 1.0\nClass-Path: dep2.jar\n\n"),
        &[("dep/A.class", &class_a)],
    );
    let mr_jar = build_jar(
        root,
        &jdk,
        &tools,
        "mr.jar",
        "META-INF/MANIFEST.MF",
        Some("Manifest-Version: 1.0\nMulti-Release: true\n\n"),
        &[
            ("dep/B.class", &class_b),
            ("dep/A.class", &class_a),
            ("META-INF/versions/8/dep/V8.class", &class_b),
            ("META-INF/versions/9/dep/Z9.class", &class_b),
            ("META-INF/versions/9/dep/M9.class", &class_b),
            ("META-INF/versions/17/dep/C17.class", &class_b),
            ("META-INF/versions/17/dep/N17.class", &class_b),
            ("META-INF/versions/17/dep/M9.class", &class_a),
            ("META-INF/versions/17/dep/Z9.class", &class_a),
            ("META-INF/versions/17/dep/A.class", &class_b),
        ],
    );
    let mr_lower = build_jar(
        root,
        &jdk,
        &tools,
        "mrlower.jar",
        "meta-inf/manifest.mf",
        Some("Manifest-Version: 1.0\nMulti-Release: true\n\n"),
        &[
            ("dep/A.class", &class_a),
            ("META-INF/versions/17/dep/Lower.class", &class_b),
        ],
    );
    let source_jar = build_jar(
        root,
        &jdk,
        &tools,
        "source.jar",
        "-",
        None,
        &[("dep/Src.java", &source)],
    );
    let jar2 = build_jar(
        root,
        &jdk,
        &tools,
        "jar2.jar",
        "-",
        None,
        &[("dep/NewType.class", &class_b), ("dep/A.class", &class_a)],
    );
    let jars = snapshot_jars(root);
    let listed = ClassFiles::snapshot(classes.join("dep"));
    let probe = Probe {
        root,
        jdk: &jdk,
        classes: &tools,
        jars: &jars,
        listed: &listed,
    };
    let source_path = join_class_path(&[classes.as_path(), source_jar.as_path()]);
    probe_file_manager(
        &probe,
        "jar",
        &join_class_path(&[dep_jar.as_path(), tools.as_path()]),
        &[],
        None,
    );
    probe_file_manager(
        &probe,
        "mixed-dir-first",
        &join_class_path(&[classes.as_path(), dep_jar.as_path(), tools.as_path()]),
        &[],
        None,
    );
    probe_file_manager(
        &probe,
        "mixed-jar-first",
        &join_class_path(&[dep_jar.as_path(), classes.as_path(), tools.as_path()]),
        &[],
        None,
    );
    probe_file_manager(
        &probe,
        "sorted",
        &join_class_path(&[classes.as_path(), dep_jar.as_path(), tools.as_path()]),
        &["-XDsortFiles=reverse"],
        None,
    );
    probe_file_manager(
        &probe,
        "manifestcp",
        &join_class_path(&[manifest_cp.as_path(), tools.as_path()]),
        &[],
        None,
    );
    probe_file_manager(
        &probe,
        "mr",
        &join_class_path(&[mr_jar.as_path(), tools.as_path()]),
        &[],
        None,
    );
    probe_file_manager(
        &probe,
        "mr17",
        &join_class_path(&[mr_jar.as_path(), tools.as_path()]),
        &["--release", "17"],
        None,
    );
    probe_file_manager(
        &probe,
        "mrlower",
        &join_class_path(&[mr_lower.as_path(), tools.as_path()]),
        &[],
        None,
    );
    probe_file_manager(
        &probe,
        "mrlower17",
        &join_class_path(&[mr_lower.as_path(), tools.as_path()]),
        &["--release", "17"],
        None,
    );
    probe_file_manager(
        &probe,
        "sourcepath",
        &join_class_path(&[dep_jar.as_path(), tools.as_path()]),
        &["-sourcepath", &source_path],
        None,
    );
    let copy_jar = root.join("work-copy.jar");
    std::fs::copy(&dep_jar, &copy_jar).unwrap();
    let copy_from = format!("-Aprobe.copyFrom={}", jar2.display());
    probe_file_manager(
        &probe,
        "mutate",
        &join_class_path(&[copy_jar.as_path(), tools.as_path()]),
        &[&copy_from],
        Some((&dep_jar, &copy_jar)),
    );
    let switch_to = format!("-Aprobe.switchTo={}", jar2.display());
    probe_file_manager(
        &probe,
        "switch",
        &join_class_path(&[dep_jar.as_path(), tools.as_path()]),
        &[&switch_to],
        None,
    );
    assert!(dep2_jar.is_file());
}

const LOADER_CHECK: &str = r#"
import java.io.IOException;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TimeZone;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.jar.Attributes;
import java.util.jar.JarEntry;
import java.util.jar.JarOutputStream;
import java.util.jar.Manifest;

public final class LoaderCheck {
    private static final String PROPERTY = "merapi.processor-loaders";
    private static final String NOTIFIER = "lombok/launch/AnnotationProcessorHider$AstModificationNotifierData.class";
    private static Path root;
    private static int archives;
    private static Path source;
    private static Method process;

    static void jar(Path jar, Path classes, String title, String version, String classPath, String extra)
            throws Exception {
        Manifest manifest = new Manifest();
        Attributes main = manifest.getMainAttributes();
        main.put(Attributes.Name.MANIFEST_VERSION, "1.0");
        if (title != null) {
            main.putValue(title, version);
        }
        if (classPath != null) {
            main.putValue("Class-Path", classPath);
        }
        try (JarOutputStream out = new JarOutputStream(Files.newOutputStream(jar), manifest)) {
            archives++;
            for (String name : new String[] {"Counting.class", NOTIFIER}) {
                out.putNextEntry(entry(name));
                out.write(Files.readAllBytes(classes.resolve(name)));
            }
            out.putNextEntry(entry("META-INF/services/javax.annotation.processing.Processor"));
            out.write("Counting".getBytes());
            if (extra != null) {
                out.putNextEntry(entry(extra));
                out.write(1);
            }
        }
    }

    static JarEntry entry(String name) {
        JarEntry entry = new JarEntry(name);
        entry.setTimeLocal(java.time.LocalDateTime.of(2020, 1, 1, 0, 0).plusSeconds(2L * archives));
        return entry;
    }

    static void archive(Path jar, Path classes, String classPath, String service, String... names) throws Exception {
        Manifest manifest = new Manifest();
        manifest.getMainAttributes().put(Attributes.Name.MANIFEST_VERSION, "1.0");
        if (classPath != null) {
            manifest.getMainAttributes().put(Attributes.Name.CLASS_PATH, classPath);
        }
        try (JarOutputStream out = new JarOutputStream(Files.newOutputStream(jar), manifest)) {
            archives++;
            for (String name : names) {
                out.putNextEntry(entry(name));
                Path file = classes.resolve(name);
                out.write(Files.exists(file) ? Files.readAllBytes(file) : "lombok".getBytes());
            }
            if (service != null) {
                out.putNextEntry(entry("META-INF/services/javax.annotation.processing.Processor"));
                out.write(service.getBytes());
            }
        }
    }

    static String notes(boolean discovered, List<Path> elements, String... extra) throws Exception {
        Path out = Files.createTempDirectory(root, "out");
        String path = String.join(java.io.File.pathSeparator, elements.stream().map(Path::toString).toList());
        List<String> options = new ArrayList<>(List.of("-d", out.toString(), "-proc:only", "-implicit:none", "-cp",
                discovered ? path : out.toString()));
        if (!discovered) {
            options.addAll(List.of("-processorpath", path));
        }
        options.addAll(List.of(extra));
        Object[] result = (Object[]) process.invoke(null, options.toArray(new String[0]),
                new String[] {source.toString()}, new String[0], false, false);
        StringBuilder notes = new StringBuilder();
        for (String field : (String[]) result[1]) {
            if (field != null && (field.startsWith("count=") || field.startsWith("shared="))) {
                notes.append(field);
            }
        }
        return notes.isEmpty() ? result[0] + " " + String.join(" ", (String[]) result[1]) + result[5]
                : notes.toString();
    }

    static void turn(String name) throws Exception {
        Method method = Class.forName("org.merapi.bridge.ProcessorLoaders").getDeclaredMethod(name);
        method.setAccessible(true);
        method.invoke(null);
    }

    static void dispose(ClassLoader loader) throws Exception {
        Field owner = loader.getClass().getDeclaredField("this$0");
        owner.setAccessible(true);
        Object manager = owner.get(loader);
        Field intercepted = manager.getClass().getDeclaredField("intercepted");
        intercepted.setAccessible(true);
        intercepted.set(manager, (java.util.function.BooleanSupplier) () -> false);
        ((java.io.Closeable) loader).close();
        Method release = loader.getClass().getDeclaredMethod("release", boolean.class);
        release.setAccessible(true);
        release.invoke(loader, false);
    }

    static void lombok(Path classes) throws Exception {
        String hider = "lombok/launch/AnnotationProcessorHider";
        String[] content = {hider + ".class", hider + "$AstModificationNotifierData.class",
                hider + "$AnnotationProcessor.class", "lombok/launch/Internal.class"};
        String service = "lombok.launch.AnnotationProcessorHider$AnnotationProcessor";
        Path directory = Files.createDirectories(root.resolve("lombok"));
        Path lombok = directory.resolve("lombok.jar");
        archive(lombok, classes, null, service, content);
        verify(lombok);
        Path other = directory.resolve("other.jar");
        archive(other, classes, null, "Counting", "Counting.class");
        String counted = "count=1 %s active=1;";
        String beside = String.format(counted, "lombok=true");
        String before = String.format(counted, "lombok=false");
        List<Path> path = List.of(lombok, other);
        for (boolean discovered : new boolean[] {false, true}) {
            String label = discovered ? "class path: " : "processor path: ";
            mode("off");
            expect(label + "off", "shared=1 false;" + beside, notes(discovered, path));
            expect(label + "off again", "shared=1 false;" + beside, notes(discovered, path));
            mode("verified");
            int count = discovered ? 3 : 1;
            expect(label + "first", "shared=" + count + " false;" + beside, notes(discovered, path));
            expect(label + "last", before + "shared=" + ++count + " true;",
                    notes(discovered, List.of(other, lombok)));
        }
        expect("alone", "shared=5 false;", notes(true, List.of(lombok)));
        for (String option : new String[] {"-processor", "-XDprocloader=java.net.URLClassLoader",
                "-XDaccessInternalAPI=true"}) {
            String[] extra = option.equals("-processor") ? new String[] {option, service} : new String[] {option};
            String actual = notes(true, path, extra);
            if (!actual.startsWith("shared=1 false;")) {
                throw new AssertionError(option + ": " + actual);
            }
        }
        expect("still idle", "shared=6 false;" + beside, notes(true, path));

        expect("missing class", "shared=7 false missing;" + beside, notes(true, path, "-Afind=Late"));
        Path late = directory.resolve("late.jar");
        Files.createDirectories(classes.resolve("late"));
        archive(late, classes, null, null, "AnnotationProcessorHider.class");
        List<Path> longer = List.of(lombok, other, late);
        expect("still missing", "shared=8 false;" + beside, notes(true, longer));
        archive(late, classes, null, null, "Late.class");
        Files.delete(late);
        archive(late, classes, null, null, "Late.class");
        expect("no longer missing", "shared=1 false;" + beside, notes(true, longer));
        expect("reused with it", "shared=2 false;" + beside, notes(true, longer));
        expect("class of the class path", "shared=3 false Counting;" + beside,
                notes(true, path, "-Afind=Counting"));
        expect("after a class of the class path", "shared=1 false;" + beside, notes(true, path));
        expect("internal class", "shared=2 false;" + beside,
                notes(true, path, "-Aload=lombok.launch.Internal"));
        expect("after an internal class", "shared=1 false;" + beside, notes(true, path));
        expect("before a refusal", "shared=2 false;" + beside, notes(true, path));

        String[][] refused = {
            {"same package", null, "lombok/Extra.class"},
            {"launcher", null, "lombok/launch/Extra.class"},
            {"versioned", null, "META-INF/versions/9/lombok/launch/Extra.class"},
            {"shadowed", null, "META-INF/ShadowClassLoader"},
            {"shadow classes", null, "SCL.lombok/lombok/Extra.SCL.lombok"},
            {"chained", "hidden.jar", "Extra.txt"},
            {"address", "file:hidden.jar", "Extra.txt"},
        };
        archive(directory.resolve("hidden.jar"), classes, null, null, "lombok/launch/Extra.class");
        for (int i = 0; i < refused.length; i++) {
            Path jar = directory.resolve("refused" + i + ".jar");
            archive(jar, classes, refused[i][1], null, refused[i][2]);
            boolean own = refused[i][0].equals("same package");
            for (List<Path> elements : List.of(List.of(jar, lombok, other), List.of(lombok, other, jar))) {
                String actual = notes(true, elements);
                if (own != actual.startsWith("shared=3 ") && own != actual.startsWith("shared=4 ")
                        || !own && !actual.startsWith("shared=1 false;")) {
                    throw new AssertionError(refused[i][0] + ": " + actual);
                }
            }
        }
        for (String name : new String[] {"lombok/Extra.class", "SCL.lombok/Extra", "META-INF/ShadowClassLoader"}) {
            Path output = directory.resolve(name.replace('/', '-'));
            Files.createDirectories(output.resolve(name).getParent());
            Files.writeString(output.resolve(name), "lombok");
            expect("directory with " + name, "shared=1 false;" + beside, notes(true, List.of(output, lombok, other)));
        }
        Path harmless = directory.resolve("harmless.jar");
        archive(harmless, classes, "absent.jar lombok.jar other.jar", null, "lombok/mapstruct/Extra.class");
        Path empty = Files.createDirectories(directory.resolve("classes"));
        expect("harmless neighbours", "shared=5 false;" + beside,
                notes(true, List.of(directory.resolve("absent"), empty, harmless, lombok, other)));

        turn("enter");
        java.util.jar.JarFile cached = ((java.net.JarURLConnection) new java.net.URI(
                "jar:" + lombok.toUri() + "!/lombok/launch/Internal.class").toURL().openConnection()).getJarFile();
        expect("stream", "shared=6 false;" + beside,
                notes(true, path, "-Astream=lombok/launch/Internal.class"));
        cached.getEntry("lombok/launch/Internal.class");
        turn("leave");
        closed("lombok");
        expect("installed file manager", "shared=7 false;" + beside, notes(true, path, "-Ainstall=true"));
        ClassLoader installed = (ClassLoader) System.getProperties().remove("installed");
        Class.forName("lombok.launch.Internal", false, installed);
        dispose(installed);
        expect("after an installed file manager", "shared=1 false;" + beside, notes(true, path));

        ExecutorService executor = Executors.newFixedThreadPool(4);
        try {
            List<Callable<String>> tasks = new ArrayList<>();
            for (int i = 0; i < 24; i++) {
                List<Path> elements = i % 2 == 0 ? path : List.of(other, lombok);
                tasks.add(() -> notes(true, elements, "-Asleep=20"));
            }
            int index = 0;
            for (Future<String> result : executor.invokeAll(tasks)) {
                if (!result.get().matches(index++ % 2 == 0 ? "shared=\\d+ false;count=1 lombok=true active=1;"
                        : "count=1 lombok=false active=1;shared=\\d+ true;")) {
                    throw new AssertionError("concurrent: " + result.get());
                }
            }
        } finally {
            executor.shutdown();
        }
        Object time = Files.getLastModifiedTime(lombok);
        Path replaced = Files.copy(lombok, directory.resolve("replaced"));
        archive(lombok, classes, null, service, content);
        Files.setLastModifiedTime(lombok, (java.nio.file.attribute.FileTime) time);
        if (Files.size(lombok) != Files.size(replaced) || Files.mismatch(lombok, replaced) < 0) {
            throw new AssertionError("not replaced by other bytes of the same size");
        }
        expect("not audited", "shared=1 false;" + beside, notes(true, path));
        expect("not audited again", "shared=1 false;" + beside, notes(true, path));
        verify(lombok);
        expect("audited", "shared=1 false;" + beside, notes(true, path));
        expect("audited again", "shared=2 false;" + beside, notes(true, path));
        closed("replaced");
    }

    static String run(String path, String... extra) throws Exception {
        Path out = Files.createTempDirectory(root, "out");
        List<String> options = new ArrayList<>(List.of("-d", out.toString(), "-proc:only", "-implicit:none",
                "-cp", out.toString(), "-processorpath", path));
        options.addAll(List.of(extra));
        Object[] result = (Object[]) process.invoke(null, options.toArray(new String[0]),
                new String[] {source.toString()}, new String[0], false, false);
        String text = String.join(" ", (String[]) result[1]);
        int start = text.indexOf("count=");
        return start < 0 ? result[0] + " " + text + result[5] : text.substring(start, text.indexOf(';', start));
    }

    static void expect(String label, String expected, String actual) {
        if (!expected.equals(actual)) {
            throw new AssertionError(label + ": expected " + expected + " but got " + actual);
        }
    }

    static void verify(Path jar) throws Exception {
        Class<?> loaders = Class.forName("org.merapi.bridge.ProcessorLoaders");
        Class<?> archive = Class.forName("org.merapi.bridge.ProcessorLoaders$Archive");
        Method stamp = Class.forName("org.merapi.bridge.CachingJavacFileManager$SharedFSInfo")
                .getDeclaredMethod("stamp", Path.class);
        stamp.setAccessible(true);
        Field level = Class.forName("org.merapi.bridge.ProcessorLoaders$Mode").getDeclaredField("VERIFIED");
        level.setAccessible(true);
        Object audited = level.get(null);
        Constructor<?> constructor = archive.getDeclaredConstructor(Object.class, audited.getClass());
        constructor.setAccessible(true);
        Field archives = loaders.getDeclaredField("ARCHIVES");
        archives.setAccessible(true);
        @SuppressWarnings("unchecked")
        Map<Path, Object> known = (Map<Path, Object>) archives.get(null);
        known.put(jar, constructor.newInstance(stamp.invoke(null, jar), audited));
    }

    static void audited() throws Exception {
        Field field = Class.forName("org.merapi.bridge.ProcessorLoaders").getDeclaredField("VERIFIED");
        field.setAccessible(true);
        @SuppressWarnings("unchecked")
        Map<String, String> digests = (Map<String, String>) field.get(null);
        expect("MapStruct digest", "5a8ffd0d76b60826cff363740937a937",
                digests.get("mapstruct-processor 1.7.0.Beta2"));
        expect("Spring Boot digest", "2d7d2cade0403e0e88c81d2aaf236c59",
                digests.get("spring-boot-configuration-processor 2.7.18"));
        if (new java.util.HashSet<>(digests.values()).size() != digests.size()) {
            throw new AssertionError("duplicate digest");
        }
        for (Map.Entry<String, String> entry : digests.entrySet()) {
            if (!entry.getValue().matches("[0-9a-f]{32}") || entry.getKey().startsWith("mapstruct-plus")
                    || entry.getKey().startsWith("therapi")) {
                throw new AssertionError("audited: " + entry);
            }
        }
    }

    static void closed(String label) throws Exception {
        Path self = Path.of("/proc/self/fd");
        if (Files.isDirectory(self)) {
            try (DirectoryStream<Path> descriptors = Files.newDirectoryStream(self)) {
                for (Path descriptor : descriptors) {
                    String target;
                    try {
                        target = Files.readSymbolicLink(descriptor).toString();
                    } catch (IOException e) {
                        continue;
                    }
                    if (target.contains(root.getFileName().toString()) && target.contains(".jar")) {
                        throw new AssertionError(label + ": " + target + " is open");
                    }
                }
            }
        }
    }

    static void mode(String value) {
        if (value == null) {
            System.clearProperty(PROPERTY);
        } else {
            System.setProperty(PROPERTY, value);
        }
    }

    public static void main(String[] args) throws Exception {
        root = Path.of(args[0]);
        Path classes = Path.of(args[1]);
        source = root.resolve("Plain.java");
        Files.writeString(source, "class Plain {}\n");
        Path services = Files.createDirectories(classes.resolve("META-INF/services"));
        Files.writeString(services.resolve("javax.annotation.processing.Processor"), "Counting\n");
        process = Class.forName("org.merapi.bridge.Host").getMethod("process", String[].class, String[].class,
                String[].class, boolean.class, boolean.class);
        String first = "count=1 lombok=false active=1";
        String second = "count=2 lombok=false active=1";

        audited();
        Path verified = root.resolve("verified.jar");
        jar(verified, classes, "Lombok-Version", "1.18.42", null, null);
        mode(null);
        expect("manifest only", first, run(verified.toString()));
        expect("manifest only again", first, run(verified.toString()));
        verify(verified);
        expect("default", first, run(verified.toString()));
        expect("default again", second, run(verified.toString()));
        mode("off");
        expect("off", first, run(verified.toString()));
        mode("verified");
        run(verified.toString(), "-Asleep=1");
        String changed = run(verified.toString(), "-Afail=true");
        if (changed.startsWith("count=1 ")) {
            throw new AssertionError("other options: not reused");
        }
        expect("options do not leak", first, run(verified.toString()));
        String before = run(verified.toString());
        expect("explicit processor", first, run(verified.toString(), "-processor", "Counting"));
        expect("custom loader", first, run(verified.toString(), "-XDprocloader=java.net.URLClassLoader"));
        expect("internal API", first, run(verified.toString(), "-XDaccessInternalAPI=true"));
        if (before.equals(run(verified.toString()))) {
            throw new AssertionError("verified: not reused after " + before);
        }
        System.setProperty("lombok.disableConfig", "true");
        expect("other property", first, run(verified.toString()));
        System.clearProperty("lombok.disableConfig");
        TimeZone zone = TimeZone.getDefault();
        run(verified.toString());
        TimeZone.setDefault(TimeZone.getTimeZone(zone.getID().equals("Asia/Tokyo") ? "UTC" : "Asia/Tokyo"));
        expect("other time zone", first, run(verified.toString()));
        TimeZone.setDefault(zone);
        Locale locale = Locale.getDefault();
        run(verified.toString());
        Locale.setDefault(locale.equals(Locale.JAPAN) ? Locale.ENGLISH : Locale.JAPAN);
        expect("other locale", first, run(verified.toString()));
        Locale.setDefault(locale);

        Path unknown = root.resolve("unknown.jar");
        jar(unknown, classes, "Lombok-Version", "1.18.999", null, null);
        Path plain = root.resolve("plain.jar");
        jar(plain, classes, null, null, null, null);
        Path chained = root.resolve("chained.jar");
        jar(chained, classes, "Lombok-Version", "1.18.42", "plain.jar", null);
        String mixed = verified + java.io.File.pathSeparator + plain;
        for (String path : new String[] {unknown.toString(), plain.toString(), chained.toString(), mixed,
                classes.toString()}) {
            expect("unverified " + path, first, run(path));
            expect("unverified again " + path, first, run(path));
        }

        mode("all");
        expect("all", first, run(plain.toString()));
        expect("all again", second, run(plain.toString()));
        expect("directory", first, run(classes.toString()));
        expect("directory again", first, run(classes.toString()));
        Object time = Files.getLastModifiedTime(plain);
        jar(plain, classes, null, null, null, "changed");
        Files.setLastModifiedTime(plain, (java.nio.file.attribute.FileTime) time);
        expect("replaced", first, run(plain.toString()));
        expect("replaced again", second, run(plain.toString()));
        closed("idle");
        Path next = root.resolve("next.jar");
        jar(next, classes, null, null, null, "another");
        Files.setLastModifiedTime(next, (java.nio.file.attribute.FileTime) time);
        Files.move(next, plain, StandardCopyOption.REPLACE_EXISTING);
        expect("moved over", first, run(plain.toString()));
        expect("moved over again", second, run(plain.toString()));
        Files.delete(plain);
        jar(plain, classes, null, null, null, "created");
        Files.setLastModifiedTime(plain, (java.nio.file.attribute.FileTime) time);
        expect("created again", first, run(plain.toString()));
        expect("created again and reused", second, run(plain.toString()));
        for (String attribute : new String[] {"Class-Path", "Sealed"}) {
            Path refused = root.resolve(attribute + ".jar");
            jar(refused, classes, attribute, attribute.equals("Sealed") ? "true" : "plain.jar", null, null);
            expect(attribute, first, run(refused.toString()));
            expect(attribute + " again", first, run(refused.toString()));
        }
        String failed = run(plain.toString(), "-Afail=true");
        if (!failed.startsWith("count=3")) {
            throw new AssertionError("failed: " + failed);
        }
        expect("after an error", first, run(plain.toString()));

        for (int i = 0; i < 9; i++) {
            Path other = root.resolve("other" + i + ".jar");
            jar(other, classes, null, null, null, null);
            expect("other " + i, first, run(other.toString()));
        }
        expect("evicted", first, run(plain.toString()));
        expect("kept", second, run(root.resolve("other8.jar").toString()));

        ExecutorService executor = Executors.newFixedThreadPool(4);
        try {
            List<Callable<String>> tasks = new ArrayList<>();
            for (int i = 0; i < 24; i++) {
                tasks.add(() -> run(verified.toString(), "-Asleep=20"));
            }
            for (Future<String> result : executor.invokeAll(tasks)) {
                if (!result.get().endsWith(" lombok=false active=1")) {
                    throw new AssertionError("concurrent: " + result.get());
                }
            }
        } finally {
            executor.shutdown();
        }
        closed("end");
        lombok(classes);
        try (DirectoryStream<Path> jars = Files.newDirectoryStream(root, "*.jar")) {
            for (Path jar : jars) {
                Files.delete(jar);
            }
        }
        System.out.println("done");
    }
}
"#;

const COUNTING_PROCESSOR: &str = r#"
import java.util.Set;
import java.util.concurrent.atomic.AtomicInteger;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.ProcessingEnvironment;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.annotation.processing.SupportedOptions;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;
import javax.tools.JavaFileManager;
import lombok.launch.AnnotationProcessorHider.AstModificationNotifierData;

@SupportedAnnotationTypes("*")
@SupportedOptions({"fail", "sleep", "load", "stream", "install"})
public final class Counting extends AbstractProcessor {
    private static final AtomicInteger COUNT = new AtomicInteger();
    private static final AtomicInteger ACTIVE = new AtomicInteger();

    @Override
    public synchronized void init(ProcessingEnvironment env) {
        super.init(env);
        int active = ACTIVE.incrementAndGet();
        env.getMessager().printMessage(Diagnostic.Kind.NOTE, "count=" + COUNT.incrementAndGet() + " lombok="
                + AstModificationNotifierData.lombokInvoked + " active=" + active + ";");
        AstModificationNotifierData.lombokInvoked = true;
        try {
            if (env.getOptions().containsKey("load")) {
                Class.forName(env.getOptions().get("load"), false, Counting.class.getClassLoader());
            }
            if (env.getOptions().containsKey("install")) {
                com.sun.tools.javac.util.Context context =
                        ((com.sun.tools.javac.processing.JavacProcessingEnvironment) env).getContext();
                JavaFileManager files = context.get(JavaFileManager.class);
                Object outputs = java.lang.reflect.Proxy.newProxyInstance(Counting.class.getClassLoader(),
                        new Class<?>[] {JavaFileManager.class}, (proxy, method, args) -> method.invoke(files, args));
                java.lang.reflect.Field table = context.getClass().getDeclaredField("ht");
                table.setAccessible(true);
                @SuppressWarnings("unchecked")
                java.util.Map<Object, Object> values = (java.util.Map<Object, Object>) table.get(context);
                values.replaceAll((key, value) -> value == files ? outputs : value);
                System.getProperties().put("installed", Counting.class.getClassLoader());
            }
            if (env.getOptions().containsKey("stream")) {
                Counting.class.getClassLoader().getResourceAsStream(env.getOptions().get("stream")).read();
            }
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
        if (env.getOptions().containsKey("sleep")) {
            try {
                Thread.sleep(Long.parseLong(env.getOptions().get("sleep")));
            } catch (InterruptedException e) {
                throw new IllegalStateException(e);
            }
        }
        if (env.getOptions().containsKey("fail")) {
            env.getMessager().printMessage(Diagnostic.Kind.ERROR, "failed");
        }
    }

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return SourceVersion.latestSupported();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment round) {
        if (round.processingOver()) {
            ACTIVE.decrementAndGet();
        }
        return false;
    }
}
"#;

const NOTIFIER_DATA: &str = r#"package lombok.launch;

import java.util.Set;
import java.util.concurrent.atomic.AtomicInteger;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.ProcessingEnvironment;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.annotation.processing.SupportedOptions;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;

public class AnnotationProcessorHider {
    public static class AstModificationNotifierData {
        public static volatile boolean lombokInvoked;
    }

    @SupportedAnnotationTypes("*")
    @SupportedOptions("find")
    public static class AnnotationProcessor extends AbstractProcessor {
        private static final AtomicInteger COUNT = new AtomicInteger();

        @Override
        public synchronized void init(ProcessingEnvironment env) {
            super.init(env);
            String found = "";
            if (env.getOptions().containsKey("find")) {
                try {
                    found = " " + Class.forName(env.getOptions().get("find")).getName();
                } catch (ClassNotFoundException e) {
                    found = " missing";
                }
            }
            env.getMessager().printMessage(Diagnostic.Kind.NOTE,
                    "shared=" + COUNT.incrementAndGet() + " " + AstModificationNotifierData.lombokInvoked + found + ";");
            AstModificationNotifierData.lombokInvoked = true;
        }

        @Override
        public SourceVersion getSupportedSourceVersion() {
            return SourceVersion.latestSupported();
        }

        @Override
        public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment round) {
            return false;
        }
    }
}

class Internal {
}
"#;

#[test]
fn raw_diagnostics_name_the_classes_of_jars_like_javac() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(root.join("Dep.java"), "package dep; public class Dep { }\n").unwrap();
    let status = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-proc:none", "-d", "classes", "Dep.java"])
        .status()
        .unwrap();
    assert!(status.success());
    let class = root.join("classes/dep/Dep.class");
    let mut bytes = std::fs::read(&class).unwrap();
    bytes[7] = 99;
    std::fs::write(&class, bytes).unwrap();
    let jar = jar_test_classes(root, &jdk, "dep", &root.join("classes"));
    std::fs::write(
        root.join("B.java"),
        "@org.merapi.testproc.Gen class B { dep.Dep d; }\n",
    )
    .unwrap();
    let class_path = join_class_path(&[&jar, &processors]);
    for lint in [&[][..], &["-Xlint:all"]] {
        let mut args = vec!["-XDrawDiagnostics", "-proc:full", "-d", "out"];
        args.extend(lint);
        args.extend(["-cp", &class_path, "B.java"]);
        std::fs::create_dir_all(root.join("out")).unwrap();
        let javac = Command::new(jdk.javac())
            .current_dir(root)
            .args(&args)
            .output()
            .unwrap();
        let mut merapi_args = vec!["--mode=javac"];
        merapi_args.extend(&args);
        let merapi = merapi(root, &jdk, &merapi_args).output().unwrap();
        let access = |stderr: &[u8]| {
            text(stderr)
                .lines()
                .filter(|line| line.contains("compiler.err.cant.access"))
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        let expected = access(&javac.stderr);
        assert_eq!(expected.len(), 1, "{}", text(&javac.stderr));
        assert!(expected[0].contains("bad.class.file.header: Dep.class,"));
        assert_eq!(expected, access(&merapi.stderr), "{lint:?}");
    }
}

#[test]
fn rounds_repeat_the_warnings_of_type_enter_and_stop_on_werror() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("G.java"),
        r#"package keep;
@javax.annotation.processing.SupportedAnnotationTypes("*")
public class G extends javax.annotation.processing.AbstractProcessor {
    private int round;
    public javax.lang.model.SourceVersion getSupportedSourceVersion() {
        return javax.lang.model.SourceVersion.latestSupported();
    }
    public boolean process(java.util.Set<? extends javax.lang.model.element.TypeElement> annotations,
            javax.annotation.processing.RoundEnvironment env) {
        if (++round <= 2) {
            processingEnv.getMessager().printMessage(javax.tools.Diagnostic.Kind.WARNING, "round " + round);
            String name = "Made" + round;
            try (var out = processingEnv.getFiler().createSourceFile("made." + name).openWriter()) {
                out.write("package made; @Deprecated public strictfp class " + name + " { }");
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
        }
        return false;
    }
}
"#,
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-proc:none", "-d", "keep", "G.java"])
        .status()
        .unwrap();
    assert!(status.success());
    let source = r#"package p;
strictfp class B extends made.Made1 {
    made.Made2 f;
    Old g;
    void m(Old o) { class L { strictfp void n(Old o) { } } }
}
"#;
    std::fs::create_dir_all(root.join("p")).unwrap();
    std::fs::write(root.join("p/B.java"), source).unwrap();
    std::fs::write(
        root.join("p/Old.java"),
        "package p; @Deprecated class Old { }\n",
    )
    .unwrap();
    let class_path = join_class_path(&[&root.join("keep"), &processors]);
    for extra in [
        &[][..],
        &["-Werror"],
        &["-nowarn", "-Werror"],
        &["-nowarn", "-Werror", "-proc:only"],
        &["-Xlint:none", "-Werror"],
    ] {
        let mut results = Vec::new();
        for tool in ["javac", "merapi"] {
            let _ = std::fs::remove_dir_all(root.join("out"));
            std::fs::create_dir_all(root.join("out")).unwrap();
            let mut args = vec!["-XDrawDiagnostics"];
            if !extra.contains(&"-Xlint:none") {
                args.push("-Xlint:all");
            }
            args.extend(["-processor", "keep.G", "-cp", &class_path, "-d", "out"]);
            args.extend(extra);
            args.extend(["p/B.java", "p/Old.java"]);
            let output = if tool == "javac" {
                Command::new(jdk.javac())
                    .current_dir(root)
                    .args(&args)
                    .output()
                    .unwrap()
            } else {
                args.insert(0, "--mode=javac");
                merapi(root, &jdk, &args).output().unwrap()
            };
            results.push((output.status.code(), without_jvm_warnings(&output.stderr)));
        }
        assert_eq!(results[0], results[1], "{extra:?}");
    }
}

#[test]
fn generated_sources_keep_the_directory_given_by_the_user() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    std::fs::write(
        root.join("G.java"),
        r#"package keep;
@javax.annotation.processing.SupportedAnnotationTypes("*")
public class G extends javax.annotation.processing.AbstractProcessor {
    private boolean done;
    public javax.lang.model.SourceVersion getSupportedSourceVersion() {
        return javax.lang.model.SourceVersion.latestSupported();
    }
    public boolean process(java.util.Set<? extends javax.lang.model.element.TypeElement> annotations,
            javax.annotation.processing.RoundEnvironment env) {
        for (var e : env.getRootElements()) {
            if (e.getSimpleName().contentEquals("Made")) {
                processingEnv.getMessager().printMessage(javax.tools.Diagnostic.Kind.WARNING, "seen", e);
            }
        }
        if (!done) {
            done = true;
            try (var out = processingEnv.getFiler().createSourceFile("made.Made").openWriter()) {
                out.write("package made; public class Made { int x = \"\"; }");
            } catch (java.io.IOException e) {
                throw new java.io.UncheckedIOException(e);
            }
        }
        return false;
    }
}
"#,
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .current_dir(root)
        .args(["-proc:none", "-d", "keep", "G.java"])
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::write(root.join("B.java"), "class B { made.Made m; }\n").unwrap();
    std::fs::create_dir_all(root.join("real")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("real", root.join("linked")).unwrap();
    let linked = root.join("linked/out").display().to_string();
    let mut cases = vec![vec!["-d", "real/out"], vec!["-d", "real", "-s", "real/src"]];
    if cfg!(unix) {
        cases.push(vec!["-d", "linked/out"]);
        cases.push(vec!["-d", &linked]);
        cases.push(vec!["-d", "real", "-s", &linked]);
    }
    let class_path = join_class_path(&[&root.join("keep"), &processors]);
    for case in cases {
        let mut results = Vec::new();
        for tool in ["javac", "merapi"] {
            std::fs::remove_dir_all(root.join("real")).unwrap();
            std::fs::create_dir_all(root.join("real/out")).unwrap();
            std::fs::create_dir_all(root.join("real/src")).unwrap();
            let mut args = vec!["-proc:full", "-processor", "keep.G", "-cp", &class_path];
            args.extend(&case);
            args.push("B.java");
            let output = if tool == "javac" {
                Command::new(jdk.javac())
                    .current_dir(root)
                    .args(&args)
                    .output()
                    .unwrap()
            } else {
                args.insert(0, "--mode=javac");
                merapi(root, &jdk, &args).output().unwrap()
            };
            results.push(without_jvm_warnings(&output.stderr));
        }
        assert_eq!(results[0].matches("Made.java:1: ").count(), 2);
        assert_eq!(results[0], results[1], "{case:?}");
    }
}

#[test]
fn processor_loaders_are_reused_only_when_verified_and_reset() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sources = root.join("loader-src");
    std::fs::create_dir_all(&sources).unwrap();
    for (name, content) in [
        ("AnnotationProcessorHider.java", NOTIFIER_DATA),
        ("Counting.java", COUNTING_PROCESSOR),
        ("LoaderCheck.java", LOADER_CHECK),
    ] {
        std::fs::write(sources.join(name), content).unwrap();
    }
    let bridge = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../java/merapi-bridge/src/org/merapi/bridge");
    let packages = [
        "api",
        "code",
        "comp",
        "file",
        "jvm",
        "main",
        "model",
        "parser",
        "processing",
        "resources",
        "tree",
        "util",
    ];
    let classes = root.join("loader-classes");
    let compile = |to: &Path, files: Vec<PathBuf>| {
        std::fs::create_dir_all(to).unwrap();
        let mut command = Command::new(jdk.javac());
        command.args(["-proc:none", "-nowarn", "-encoding", "UTF-8", "-d"]);
        command.arg(to);
        for package in packages {
            command.arg("--add-exports").arg(format!(
                "jdk.compiler/com.sun.tools.javac.{package}=ALL-UNNAMED"
            ));
        }
        let output = command.args(files).output().unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
    };
    let processors = root.join("loader-processors");
    compile(
        &processors,
        vec![
            sources.join("AnnotationProcessorHider.java"),
            sources.join("Counting.java"),
        ],
    );
    let mut files: Vec<PathBuf> = std::fs::read_dir(&bridge)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    if cfg!(windows) {
        let native = "static native String stamp(String path);";
        let content = "static String stamp(String path) {\n        try {\n            return java.util.Arrays.toString(java.security.MessageDigest.getInstance(\"SHA-256\").digest(java.nio.file.Files.readAllBytes(Path.of(path))));\n        } catch (java.io.IOException | java.security.GeneralSecurityException e) {\n            return null;\n        }\n    }";
        let host = std::fs::read_to_string(bridge.join("Host.java")).unwrap();
        assert!(host.contains(native));
        std::fs::write(sources.join("Host.java"), host.replace(native, content)).unwrap();
        files.retain(|file| !file.ends_with("Host.java"));
        files.push(sources.join("Host.java"));
    }
    files.push(sources.join("LoaderCheck.java"));
    compile(&classes, files);
    let mut command = Command::new(jdk.java());
    command.arg("-XX:-UsePerfData");
    for package in packages {
        command.arg(format!(
            "--add-opens=jdk.compiler/com.sun.tools.javac.{package}=ALL-UNNAMED"
        ));
    }
    let output = command
        .arg("-cp")
        .arg(&classes)
        .arg("LoaderCheck")
        .arg(root)
        .arg(&processors)
        .output()
        .unwrap();
    assert!(
        output.status.success() && text(&output.stdout).trim() == "done",
        "{}{}",
        text(&output.stdout),
        text(&output.stderr)
    );
    dir.close().unwrap();
}

const MAKER_PROCESSOR: &str = r#"package make;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.io.Writer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.annotation.processing.SupportedOptions;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;

@SupportedAnnotationTypes("*")
@SupportedOptions({"make.ask", "make.from", "make.to", "make.sources"})
public class Maker extends AbstractProcessor {
    private int round;

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return SourceVersion.latestSupported();
    }

    private void look(String when) {
        StringBuilder text = new StringBuilder(when);
        for (String name : new String[] {"dep.Old", "dep.sub.New", "dep.sub.deep.Deep", "plain.Plain", "gen.Uses"}) {
            text.append(' ').append(processingEnv.getElementUtils().getTypeElement(name) != null);
        }
        processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE, text);
    }

    private static void copy(Path from, Path to) throws IOException {
        Files.createDirectories(to.getParent());
        Files.copy(from, to);
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment env) {
        round++;
        if (round != 1 || processingEnv.getOptions().containsKey("make.ask")) {
            look("round " + round);
        }
        if (round != 1) {
            return false;
        }
        processingEnv.getElementUtils().getTypeElement("dep.none.None");
        processingEnv.getElementUtils().getTypeElement("none.None");
        Path from = Path.of(processingEnv.getOptions().get("make.from"));
        Path to = Path.of(processingEnv.getOptions().get("make.to"));
        try {
            copy(from.resolve("dep/sub/New.class"), to.resolve("dep/sub/New.class"));
            copy(from.resolve("dep/sub/deep/Deep.class"), to.resolve("dep/sub/deep/Deep.class"));
            Path plain = Path.of(processingEnv.getOptions().get("make.sources")).resolve("plain/Plain.java");
            Files.createDirectories(plain.getParent());
            Files.writeString(plain, "package plain; public class Plain { }");
            look("made");
            try (Writer out = processingEnv.getFiler().createSourceFile("gen.Uses").openWriter()) {
                out.write("package gen; import dep.sub.*; import dep.sub.deep.Deep; import plain.*;"
                        + " public class Uses { public New a; Deep b; Plain c; dep.Old d; }");
            }
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        look("written");
        return false;
    }
}
"#;

#[test]
fn packages_created_during_a_round_are_seen_like_javac() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("maker-src/make/Maker.java", MAKER_PROCESSOR);
    write("dep-src/Old.java", "package dep; public class Old { }");
    write("dep-src/New.java", "package dep.sub; public class New { }");
    write(
        "dep-src/Deep.java",
        "package dep.sub.deep; public class Deep { }",
    );
    write(
        "before/p/A.java",
        "package p; public class A { dep.Old a; dep.sub.New b; plain.Plain c; gen.Uses d; dep.sub.deep.Deep e; }",
    );
    write(
        "during/p/A.java",
        "package p; public class A { dep.Old a; gen.Uses d; }",
    );
    let compile = |to: &str, sources: &[&str]| {
        let output = Command::new(jdk.javac())
            .args(["-proc:none", "-d"])
            .arg(root.join(to))
            .args(sources.iter().map(|s| root.join(s)))
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
    };
    compile("maker", &["maker-src/make/Maker.java"]);
    compile(
        "made",
        &["dep-src/Old.java", "dep-src/New.java", "dep-src/Deep.java"],
    );
    let old = std::fs::read(root.join("made/dep/Old.class")).unwrap();
    compile("jar-classes", &["dep-src/Old.java"]);
    let jar = jar_test_classes(root, &jdk, "other", &root.join("jar-classes"));
    for (with_jar, source) in [
        (false, "before"),
        (true, "before"),
        (false, "during"),
        (true, "during"),
    ] {
        for lint in [&[][..], &["-Xlint:all"], &["-Xlint:all", "-sourcepath"]] {
            let mut results = Vec::new();
            for tool in ["javac", "merapi"] {
                let work = root.join("work");
                let _ = std::fs::remove_dir_all(&work);
                for name in ["deps/dep", "out", "sources"] {
                    std::fs::create_dir_all(work.join(name)).unwrap();
                }
                std::fs::write(work.join("deps/dep/Old.class"), &old).unwrap();
                #[cfg(unix)]
                {
                    std::fs::rename(work.join("deps/dep"), work.join("linked")).unwrap();
                    std::os::unix::fs::symlink(work.join("linked"), work.join("deps/dep")).unwrap();
                }
                let mut args: Vec<String> = vec![
                    "-proc:full".into(),
                    "-processorpath".into(),
                    root.join("maker").display().to_string(),
                    "-processor".into(),
                    "make.Maker".into(),
                    "-implicit:class".into(),
                    format!("-Amake.from={}", root.join("made").display()),
                    format!("-Amake.to={}", work.join("deps").display()),
                    format!("-Amake.sources={}", work.join("sources").display()),
                    "-d".into(),
                    work.join("out").display().to_string(),
                ];
                let deps = work.join("deps");
                let sources = work.join("sources");
                let mut path: Vec<&Path> = vec![&deps, &sources];
                if with_jar {
                    path.push(&jar);
                }
                args.extend(["-cp".into(), join_class_path(&path)]);
                for option in lint {
                    args.push(option.to_string());
                    if *option == "-sourcepath" {
                        args.push(sources.display().to_string());
                    }
                }
                if source == "before" {
                    args.push("-Amake.ask".into());
                }
                args.push(root.join(source).join("p/A.java").display().to_string());
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                let output = if tool == "javac" {
                    Command::new(jdk.javac())
                        .current_dir(root)
                        .args(&args)
                        .output()
                        .unwrap()
                } else {
                    merapi(root, &jdk, &args).output().unwrap()
                };
                let mut classes = Vec::new();
                class_bytes(&work.join("out"), &work.join("out"), &mut classes);
                classes.sort();
                results.push((
                    output.status.code(),
                    without_jvm_warnings(&output.stderr),
                    classes,
                ));
            }
            assert_eq!(
                results[0].0 == Some(0),
                source == "during",
                "{}",
                results[0].1
            );
            assert!(
                results[0].1.contains(if source == "during" {
                    "made true true true true false"
                } else {
                    "made true false"
                }),
                "{}",
                results[0].1
            );
            assert_eq!(results[0], results[1], "{with_jar} {source} {lint:?}");
        }
    }
}

const ANNOTATED_PROCESSOR: &str = r##"package pr;
import java.io.*; import java.util.*; import javax.annotation.processing.*; import javax.lang.model.SourceVersion; import javax.lang.model.element.*; import javax.lang.model.type.*; import javax.tools.*;
@SupportedAnnotationTypes({"t.Reg", "t.Regs", "t.Inh"}) @SupportedOptions({"mode"})
public class P extends AbstractProcessor {
  StringBuilder all = new StringBuilder(); int round;
  public SourceVersion getSupportedSourceVersion() { return SourceVersion.latestSupported(); }
  void walk(TypeElement t, String in) {
    var E = processingEnv.getElementUtils(); all.append(in).append(t.getKind()).append(' ').append(t).append(' ').append(t.getModifiers()).append(" ext ").append(t.getSuperclass()).append(' ').append(t.getInterfaces()).append(" ann ").append(E.getAllAnnotationMirrors(t)).append(" doc ").append(E.getDocComment(t)).append('\n');
    for (Element m : t.getEnclosedElements()) { all.append(in).append("  ").append(m.getKind()).append(' ').append(m).append(':').append(m.asType()).append(' ').append(m.getAnnotationMirrors()); if (m instanceof ExecutableElement x) all.append(x.getParameters()).append(x.getThrownTypes()); if (m instanceof VariableElement v) all.append(v.getConstantValue()); all.append('\n'); }
    if (in.length() < 4 && t.getSuperclass() instanceof DeclaredType d && !d.toString().startsWith("java.")) walk((TypeElement) d.asElement(), in + "  ");
  }
  public boolean process(Set<? extends TypeElement> as, RoundEnvironment r) {
    round++; String mode = processingEnv.getOptions().getOrDefault("mode", ""); all.append("round ").append(round).append(' ').append(as).append(' ').append(r.processingOver()).append('\n');
    if (mode.equals("roots") && !r.processingOver()) all.append(r.getRootElements()).append('\n');
    if (mode.equals("other")) all.append(r.getElementsAnnotatedWith(processingEnv.getElementUtils().getTypeElement("t.Other"))).append('\n');
    if (mode.equals("print")) System.out.println("printed " + round);
    var E = processingEnv.getElementUtils(); Set<Element> es = new LinkedHashSet<>(); for (String n : new String[] {"t.Reg", "t.Regs", "t.Inh"}) { TypeElement a = E.getTypeElement(n); if (a != null) es.addAll(r.getElementsAnnotatedWith(a)); }
    for (Element e : es) { all.append(e.getKind()).append(' ').append(e).append(" in ").append(e.getEnclosingElement()).append(' ').append(e.getAnnotationMirrors()).append('\n'); processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE, "seen " + e, e);
      if (e instanceof TypeElement t) { walk(t, "  "); PackageElement p = E.getPackageOf(t); all.append("  pkg ").append(p.getEnclosedElements()).append(p.getAnnotationMirrors()).append('\n');
        if (round == 1 && t.getNestingKind() == NestingKind.TOP_LEVEL) try (Writer w = processingEnv.getFiler().createSourceFile(p + "." + t.getSimpleName() + "Gen", t).openWriter()) { w.write("package " + p + "; @t.Inh public class " + t.getSimpleName() + "Gen { public " + t.getSimpleName() + " x; }"); } catch (IOException x) { throw new UncheckedIOException(x); } } }
    if (mode.equals("dup") && round == 1) try { processingEnv.getFiler().createSourceFile("a.Plain").openWriter().close(); } catch (IOException x) { processingEnv.getMessager().printMessage(Diagnostic.Kind.WARNING, x.toString()); }
    for (String n : new String[] {"a.Plain", "a.Aux", "a.Outer.In", "b.Far", "a.UsesGen", "no.Such"}) { TypeElement t = E.getTypeElement(n); all.append(n).append(' ').append(t).append(t == null ? "" : " " + t.getEnclosedElements()).append('\n'); if (t != null && round < 3) walk(t, "    "); }
    if (mode.equals("merge") && r.processingOver()) try { var F = processingEnv.getFiler(); all.append(F.getResource(StandardLocation.CLASS_OUTPUT, "", "read.txt").getCharContent(true));
      for (String n : new String[] {"META-INF/services/x.Svc", "same.txt", "kept/new.txt", "fresh/deep/new.txt"}) { String old = ""; try { old = F.getResource(StandardLocation.CLASS_OUTPUT, "", n).getCharContent(true).toString(); } catch (IOException x) { }
        try (Writer w = F.createResource(StandardLocation.CLASS_OUTPUT, "", n).openWriter()) { w.write(n.equals("same.txt") ? old : old + "a.One\n"); } } } catch (IOException x) { throw new UncheckedIOException(x); }
    if (r.processingOver()) try (Writer w = processingEnv.getFiler().createResource(StandardLocation.CLASS_OUTPUT, "", "all.txt").openWriter()) { w.write(all.toString()); } catch (IOException x) { throw new UncheckedIOException(x); }
    return false;
  }
}
"##;

const LINTS: &str = r##"package c; import dep.Old; import java.util.*;
/** first */ /** second */
public class Lints extends ArrayList implements java.io.Serializable { Old o; List l; Object p; Integer i = new Integer(3);
  public Lints() { m(); } /** @deprecated x */ public void m() { synchronized (i) { } int /** y */ z = 1 / 0; }
  void v(List<String>... p) { } Old old(dep.Gone g) { return null; } @Override public boolean equals(Object o) { return true; } }
"##;

const OTHER_PROCESSOR: &str = r##"package pr;
import java.io.*; import java.util.*; import javax.annotation.processing.*; import javax.lang.model.SourceVersion; import javax.lang.model.element.*; import javax.tools.*;
@SupportedAnnotationTypes("t.Other") @SupportedOptions("other")
public class Q extends AbstractProcessor {
  public SourceVersion getSupportedSourceVersion() { return SourceVersion.latestSupported(); }
  public boolean process(Set<? extends TypeElement> as, RoundEnvironment r) {
    if (processingEnv.getOptions().containsKey("other")) processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE, "roots " + r.getRootElements());
    for (TypeElement a : as) for (Element e : r.getElementsAnnotatedWith(a)) { processingEnv.getMessager().printMessage(Diagnostic.Kind.WARNING, "other " + e, e);
      try (Writer w = processingEnv.getFiler().createSourceFile("c." + e.getSimpleName() + "Q", e).openWriter()) { w.write("package c; @t.Reg class " + e.getSimpleName() + "Q { }"); } catch (IOException x) { throw new UncheckedIOException(x); } }
    return true;
  }
}
"##;

const ANNOTATED_FILES: &[(&str, &str)] = &[
    (
        "ann/t/BinaryBase.java",
        r##"package t; @Inh public class BinaryBase { }"##,
    ),
    (
        "ann/t/Inh.java",
        r##"package t; @java.lang.annotation.Inherited public @interface Inh { }"##,
    ),
    (
        "ann/t/Other.java",
        r##"package t; public @interface Other { }"##,
    ),
    (
        "ann/t/Reg.java",
        r##"package t;
import java.lang.annotation.*;
@Retention(RetentionPolicy.SOURCE) @Repeatable(Regs.class) public @interface Reg { String value() default ""; Class<?> type() default Object.class; }"##,
    ),
    (
        "ann/t/Regs.java",
        r##"package t; public @interface Regs { Reg[] value(); }"##,
    ),
    (
        "main/a/Base.java",
        r##"package a; @t.Inh class Base { protected Other2 o; }"##,
    ),
    (
        "main/a/Middle.java",
        r##"package a; class Middle<T> extends Base { T t; }"##,
    ),
    (
        "main/a/One.java",
        r##"package a;
import t.*;
/** Doc of One. */
@Reg(value = "one", type = Plain.class) public class One extends Middle<String> implements b.Face { Plain p; OneGen g; @Override public void face(b.Far f) { } static final int K = Plain.C + 1; }"##,
    ),
    ("main/a/Other2.java", r##"package a; class Other2 { }"##),
    (
        "main/a/Outer.java",
        r##"package a; public class Outer { class In extends Base { } static class Q { @t.Reg("field") @t.Reg("twice") int f; } }"##,
    ),
    (
        "main/a/Plain.java",
        r##"package a;
import b.*;
/** Plain doc. */
public class Plain { public static final int C = 41; Far far; TwoGen gen; Aux aux; void m() { @t.Reg("local") int x = 1; } }
class Aux { @Deprecated int z; }
class AuxOfPlain { }"##,
    ),
    (
        "main/a/SubSub.java",
        r##"package a; class SubSub extends Middle<Integer> { }"##,
    ),
    (
        "main/a/Two.java",
        r##"package a; @t.Reg("two") public class Two { }"##,
    ),
    (
        "main/a/UsesGen.java",
        r##"package a; class UsesGen { TwoGen t; OneGen u; int v = new TwoGen().x.hashCode(); }"##,
    ),
    (
        "main/b/Face.java",
        r##"package b; public interface Face { void face(Far f); }"##,
    ),
    (
        "main/b/Far.java",
        r##"package b; public class Far { public Far next; a.Plain back; }"##,
    ),
    (
        "main/b/Members.java",
        r##"package b; import t.Reg; public class Members { void m(@Reg("param") int a) { } <@Reg("tp") T> void g() { } enum E { @Reg("const") A } record R(@Reg("comp") int c) { } }"##,
    ),
    (
        "main/b/Two2.java",
        r##"package b; import t.*; @Reg("two") public class Two2 { }"##,
    ),
    (
        "main/dep/Gone.java",
        r##"package dep; @Deprecated(forRemoval = true) public class Gone { }"##,
    ),
    (
        "main/dep/Old.java",
        r##"package dep; @Deprecated public class Old { }"##,
    ),
    (
        "main/c/Plain3.java",
        r##"package c; @Deprecated @t.Other class Plain3 { @Override public String toString() { return ""; } }"##,
    ),
    (
        "main/c/package-info.java",
        r##"@t.Reg("package") package c; "##,
    ),
];

#[test]
fn annotated_units_give_the_results_of_the_full_round() {
    let Some((dir, _, jdk)) = setup() else {
        return;
    };
    let root = dir.path();
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("proc/pr/P.java", ANNOTATED_PROCESSOR);
    write("proc/pr/Q.java", OTHER_PROCESSOR);
    let mut annotations = Vec::new();
    let mut sources = Vec::new();
    for (path, text) in ANNOTATED_FILES {
        write(path, text);
        if path.starts_with("ann/") {
            annotations.push(root.join(path));
        } else {
            sources.push(root.join(path));
        }
    }
    for i in 0..40 {
        let path = format!("main/c/F{i}.java");
        write(
            &path,
            &format!(
                "package c; public class F{i} {{ F{} f; @Deprecated void m() {{ }} }}",
                (i + 1) % 40
            ),
        );
        sources.push(root.join(path));
    }
    let compile = |to: &str, files: &[PathBuf]| {
        let output = Command::new(jdk.javac())
            .args(["-proc:none", "-d"])
            .arg(root.join(to))
            .args(files)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
    };
    compile("ann-classes", &annotations);
    let services = "META-INF/services/javax.annotation.processing.Processor";
    for (to, name) in [("proc-classes", "P"), ("other-classes", "Q")] {
        compile(to, &[root.join(format!("proc/pr/{name}.java"))]);
        write(&format!("{to}/{services}"), &format!("pr.{name}"));
    }
    let jar = jar_test_classes(root, &jdk, "ann", &root.join("ann-classes"));
    let class_path = root.join("ann-classes").display().to_string();
    let processors = root.join("proc-classes").display().to_string();
    let both = std::env::join_paths([root.join("proc-classes"), root.join("other-classes")])
        .unwrap()
        .into_string()
        .unwrap();
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let run = |sources: &[PathBuf], options: &[&str], annotated: bool| {
        let out = root.join("out");
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(out.join("kept/empty")).unwrap();
        for name in ["META-INF/services/x.Svc", "same.txt", "read.txt"] {
            write(&format!("out/{name}"), "user.Manual\n");
            std::fs::File::options()
                .write(true)
                .open(out.join(name))
                .and_then(|file| file.set_modified(old))
                .unwrap();
        }
        let mut command = merapi(root, &jdk, &["-proc:full"]);
        if !options.contains(&"-processorpath") {
            command.args(["-processorpath", &processors]);
        }
        if !options.contains(&"--module-path") {
            command.args(["-cp", &class_path]);
        }
        command.args(options).arg("--times").arg("-d").arg(&out);
        if annotated {
            command.arg("-XDmerapi.processing=annotated");
        }
        let output = command.args(sources).output().unwrap();
        let (times, stderr) = split_times(&output.stderr);
        let mut files = Vec::new();
        let mut directories = vec![out.clone()];
        while let Some(directory) = directories.pop() {
            for entry in std::fs::read_dir(&directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    files.push((path.clone(), None, false));
                    directories.push(path);
                } else {
                    let untouched = path.metadata().unwrap().modified().unwrap() == old;
                    files.push((path.clone(), Some(std::fs::read(&path).unwrap()), untouched));
                }
            }
        }
        files.sort();
        let result = (
            output.status.code(),
            text(&output.stdout),
            without_jvm_warnings(stderr.as_bytes()),
            files,
        );
        (result, times.join(" "))
    };
    write(
        "implicit/s/Implicit.java",
        "package s; public class Implicit { sun.misc.Unsafe u; String s = \"\"\"\n  a \n\t b\n  \"\"\"; }",
    );
    let implicit = root.join("implicit").display().to_string();
    let jar = jar.display().to_string();
    let cases: &[(&str, &str, &[&str], &str)] = &[
        ("", "", &[], "annotated.roots"),
        (
            "main/a/package-info.java",
            "@t.Other @Deprecated package a;",
            &[],
            "annotated.roots",
        ),
        ("", "", &["-Xlint:all", "-parameters"], "annotated.roots"),
        ("", "", &["-Amode=dup"], "annotated.roots"),
        ("", "", &["-Amode=print"], "annotated.roots"),
        ("", "", &["-proc:only"], ""),
        ("", "", &["-Amode=roots"], "full.root-elements"),
        ("", "", &["-Amode=other"], "full.other-annotation"),
        (
            "main/b/FromBinary.java",
            "package b; class FromBinary extends t.BinaryBase { }",
            &[],
            "full.annotations",
        ),
        (
            "main/module-info.java",
            "module m { requires ann; exports a; }",
            &["--module-path", &jar],
            "annotated.roots",
        ),
        (
            "main/c/Syntax.java",
            "package c; class Syntax { int f( { }",
            &[],
            "",
        ),
        (
            "main/c/Body.java",
            "package c; class Body { int f() { return \"s\"; } }",
            &[],
            "full.errors",
        ),
        (
            "main/c/Header.java",
            "package c; class Header extends Nope { Gone g; }",
            &[],
            "full.errors",
        ),
        (
            "main/c/Cycle.java",
            "package c; class Cycle extends Cycle2 { } class Cycle2 extends Cycle { }",
            &[],
            "full.errors",
        ),
        ("", "", &["-Amode=merge"], "annotated.roots"),
        (
            "main/b/FromBinary.java",
            "package b; class FromBinary extends t.BinaryBase { }",
            &["-Amode=merge"],
            "full.annotations",
        ),
        (
            "main/c/Body.java",
            "package c; class Body { int f() { return \"s\"; } }",
            &["-Amode=merge"],
            "full.errors",
        ),
        ("", "", &["-processorpath", &both], "annotated.roots"),
        (
            "",
            "",
            &["-processorpath", &both, "-Aother", "-Amode=merge"],
            "full.root-elements",
        ),
        (
            "main/c/Text.java",
            "package c; class Text { String s = \"\"\"\n  a \n\t b\n  \"\"\"; }",
            &["-Xlint:text-blocks"],
            "annotated.roots",
        ),
        (
            "main/a/UsesAux.java",
            "package a; class UsesAux { AuxOfPlain a; }",
            &["-Xlint:auxiliaryclass"],
            "annotated.roots",
        ),
        (
            "main/a/UsesAux.java",
            "package a; class UsesAux { void m() { new AuxOfPlain(); } }",
            &["-Xlint:all", "-Werror"],
            "full.errors",
        ),
        (
            "main/c/Strict.java",
            "package c; class Strict { strictfp void m() { } }",
            &[],
            "annotated.roots",
        ),
        (
            "main/c/Internal.java",
            "package c; class Internal { sun.misc.Unsafe a; sun.misc.Unsafe b; }",
            &["-Amode=merge"],
            "full.warnings",
        ),
        (
            "main/c/Lints.java",
            LINTS,
            &["-Xlint:all"],
            "annotated.roots",
        ),
        (
            "main/c/Lints.java",
            LINTS,
            &["-Xlint:all", "-Xmaxwarns", "2", "-Werror"],
            "full.errors",
        ),
        (
            "main/module-info.java",
            "/** @deprecated x */ module m { requires transitive ann; exports a; exports c to no.such; }",
            &["--module-path", &jar, "-Xlint:all", "-Amode=merge"],
            "annotated.roots",
        ),
        (
            "main/c/UsesImplicit.java",
            "package c; class UsesImplicit { s.Implicit i; }",
            &["-Xlint:text-blocks", "-sourcepath", &implicit],
            "full.warnings",
        ),
        ("main/c/Twice.java", "package c; class F1 { }", &[], ""),
        (
            "main/c/Flow.java",
            "package c; class Flow { int f() { } }",
            &[],
            "annotated.roots",
        ),
    ];
    for (path, source, options, expected) in cases {
        let mut sources = sources.clone();
        if !path.is_empty() {
            write(path, source);
            sources.insert(0, root.join(path));
        }
        let (full, times) = run(&sources, options, false);
        assert!(!times.contains("annotated"), "{times}");
        let (own, times) = run(&sources, options, true);
        assert!(times.contains(expected), "{path} {options:?}: {times}");
        assert_eq!(own.0, full.0, "{path} {options:?}");
        assert_eq!(own.1, full.1, "{path} {options:?}");
        assert_eq!(own.2, full.2, "{path} {options:?}");
        assert!(own.3 == full.3, "{path} {options:?}: other files");
        if options.contains(&"-Werror") {
            let out = root.join("out");
            let _ = std::fs::remove_dir_all(&out);
            std::fs::create_dir_all(&out).unwrap();
            let javac = Command::new(jdk.javac())
                .args([
                    "-proc:full",
                    "-processorpath",
                    &processors,
                    "-cp",
                    &class_path,
                ])
                .args(*options)
                .arg("-d")
                .arg(&out)
                .args(&sources)
                .output()
                .unwrap();
            assert_eq!(full.0, javac.status.code(), "{path} {options:?}");
            assert_eq!(
                full.2,
                without_jvm_warnings(&javac.stderr),
                "{path} {options:?}"
            );
        }
    }
}

const TALKER: &str = "import java.util.*;\nimport javax.annotation.processing.*;\nimport javax.lang.model.SourceVersion;\nimport javax.lang.model.element.*;\nimport javax.tools.Diagnostic.Kind;\n@SupportedAnnotationTypes(\"*\")\npublic class Talker extends AbstractProcessor {\n  public SourceVersion getSupportedSourceVersion() { return SourceVersion.latest(); }\n  public boolean process(Set<? extends TypeElement> s, RoundEnvironment r) {\n    if (r.processingOver()) return false;\n    Messager m = processingEnv.getMessager();\n    TypeElement z = processingEnv.getElementUtils().getTypeElement(\"Z\");\n    boolean fails = processingEnv.getOptions().containsKey(\"fail\");\n    m.printMessage(fails ? Kind.ERROR : Kind.WARNING, \"on the class\", z);\n    for (Element e : z.getEnclosedElements())\n      if (e.getSimpleName().contentEquals(\"m\")) m.printMessage(Kind.NOTE, \"on the method\", e);\n      else if (e.getSimpleName().contentEquals(\"f\")) m.printMessage(Kind.MANDATORY_WARNING, \"on the annotation\", e, e.getAnnotationMirrors().get(0));\n    m.printMessage(Kind.WARNING, \"alone\");\n    return false;\n  }\n}\n";

fn talker(dir: &Path, jdk: &merapi_testkit::Jdk) -> PathBuf {
    let classes = dir.join("talker");
    std::fs::create_dir_all(classes.join("META-INF/services")).unwrap();
    std::fs::write(dir.join("Talker.java"), TALKER).unwrap();
    let status = Command::new(jdk.javac())
        .args(["-proc:none", "-d"])
        .arg(&classes)
        .arg(dir.join("Talker.java"))
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::write(
        classes.join("META-INF/services/javax.annotation.processing.Processor"),
        "Talker\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Z.java"),
        "class Z {\n\t@Deprecated int f;\n\tvoid m(int a) { }\n}\n",
    )
    .unwrap();
    classes
}

#[test]
fn ecj_runs_the_processors_of_the_class_path() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let run = |out: &str, flags: &[&str]| {
        std::fs::create_dir_all(dir.path().join(out)).unwrap();
        let output = merapi(dir.path(), &jdk, &["--mode=ecj", "-21", "-d", out])
            .args(flags)
            .arg("src/p/A.java")
            .output()
            .unwrap();
        (
            output.status.success(),
            dir.path().join(out).join("p/AGen.class").is_file(),
        )
    };
    let path = processors.to_str().unwrap();
    assert_eq!(run("a", &["-cp", path]), (true, true));
    assert!(dir.path().join("p/AGen.java").is_file());
    std::fs::remove_dir_all(dir.path().join("p")).unwrap();
    assert_eq!(run("b", &["-cp", path, "-s", "b"]), (true, true));
    assert!(dir.path().join("b/p/AGen.java").is_file());
    assert!(!dir.path().join("p").exists());
    assert_eq!(run("c", &["-cp", path, "-proc:none"]), (false, false));
    assert_eq!(
        run("d", &["-cp", path, "-processorpath", "src"]),
        (false, false)
    );
    assert_eq!(
        run("e", &["-processorpath", path, "-cp", path]),
        (true, true)
    );
}

#[test]
fn ecj_prints_the_messages_of_the_processors() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let classes = talker(dir.path(), &jdk);
    let run = |flags: &[&str]| {
        std::fs::remove_dir_all(dir.path().join("out")).ok();
        let output = merapi(dir.path(), &jdk, &["--mode=ecj", "-21", "-d", "out", "-cp"])
            .arg(&classes)
            .args(flags)
            .arg("Z.java")
            .output()
            .unwrap();
        let shown = text(&output.stderr);
        let lines: Vec<String> = shown
            .lines()
            .map(|line| match (line.find(" in "), line.find("Z.java (at")) {
                (Some(start), Some(end)) => format!("{} in {}", &line[..start], &line[end..]),
                _ => line.to_string(),
            })
            .collect();
        let written = dir.path().join("out/Z.class").is_file();
        (output.status.success(), written, lines.join("\n"))
    };
    let expected = |kind: &str, summary: &str| {
        format!(
            "----------\n1. {kind} in Z.java (at line 1)\n\tclass Z {{\n\t      ^\non the class\n----------\n2. WARNING in Z.java (at line 2)\n\t@Deprecated int f;\n\t^^^^^^^^^^^\non the annotation\n----------\n3. INFO in Z.java (at line 3)\n\tvoid m(int a) {{ }}\n\t     ^^^^^^^^\non the method\n----------\n4. WARNING: alone\n{summary}"
        )
    };
    assert_eq!(
        run(&[]),
        (
            true,
            true,
            expected("WARNING", "4 problems (0 errors, 3 warnings, 1 info)")
        )
    );
    assert_eq!(
        run(&["-Afail"]),
        (
            false,
            true,
            expected("ERROR", "4 problems (1 error, 2 warnings, 1 info)")
        )
    );
    assert_eq!(run(&["-nowarn"]), (true, true, String::new()));
    std::fs::write(
        dir.path().join("Z.java"),
        "class Z {\n\tint x = \"s\";\n\tAbsent a;\n}\n",
    )
    .unwrap();
    let errors = "----------\n1. ERROR in Z.java (at line 2)\n\tint x = \"s\";\n\t        ^^^\nType mismatch: cannot convert from String to int\n----------\n2. ERROR in Z.java (at line 3)\n\tAbsent a;\n\t^^^^^^\nAbsent cannot be resolved to a type\n----------\n";
    let messages = "----------\n3. WARNING in Z.java (at line 1)\n\tclass Z {\n\t      ^\non the class\n----------\n4. WARNING: alone\n4 problems (2 errors, 2 warnings)";
    let shown = run(&[]);
    assert_eq!(shown, (false, false, format!("{errors}{messages}")));
}

fn failing_lombok(dir: &Path, jdk: &merapi_testkit::Jdk) -> PathBuf {
    let classes = dir.join("lombok");
    std::fs::create_dir_all(classes.join("META-INF/services")).unwrap();
    std::fs::create_dir_all(dir.join("lombok-src/lombok")).unwrap();
    let source = dir.join("lombok-src/lombok/Old.java");
    std::fs::write(
        &source,
        "package lombok;\nimport java.util.*;\nimport javax.annotation.processing.*;\nimport javax.lang.model.element.*;\n@SupportedAnnotationTypes(\"*\")\npublic class Old extends AbstractProcessor {\n  public void init(ProcessingEnvironment e) { throw new ExceptionInInitializerError(\"too old\"); }\n  public boolean process(Set<? extends TypeElement> s, RoundEnvironment r) { throw new Error(\"called\"); }\n}\n",
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .args(["-proc:none", "-d"])
        .arg(&classes)
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::write(
        classes.join("META-INF/services/javax.annotation.processing.Processor"),
        "lombok.Old\n",
    )
    .unwrap();
    classes
}

#[test]
fn ecj_ignores_a_lombok_that_does_not_start() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    let lombok = failing_lombok(dir.path(), &jdk);
    let run = |order: [&Path; 2], flags: &[&str]| {
        std::fs::remove_dir_all(dir.path().join("out")).ok();
        let path = std::env::join_paths(order).unwrap();
        let output = merapi(dir.path(), &jdk, &["--mode=ecj", "-21", "-d", "out", "-cp"])
            .arg(&path)
            .args(flags)
            .arg("src/p/A.java")
            .output()
            .unwrap();
        let generated = dir.path().join("out/p/AGen.class").is_file();
        (output.status.success(), generated, text(&output.stderr))
    };
    for order in [[&*lombok, &*processors], [&*processors, &*lombok]] {
        let (success, generated, shown) = run(order, &["-failOnWarning"]);
        assert!(success && generated, "{shown}");
        assert_eq!(shown.matches("Lombok is ignored: ").count(), 1, "{shown}");
        assert!(
            shown.contains("java.lang.ExceptionInInitializerError: too old"),
            "{shown}"
        );
        assert!(!shown.contains("problem"), "{shown}");
    }
    let path = std::env::join_paths([&lombok, &processors]).unwrap();
    let explicit = ["-processorpath", path.to_str().unwrap()];
    let (success, _, shown) = run([&lombok, &processors], &explicit);
    assert!(!success && !shown.contains("Lombok is ignored"), "{shown}");
}

#[test]
fn ecj_compiles_without_the_discovered_processors_on_an_old_jdk() {
    let old = merapi_testkit::jdk::discover()
        .into_iter()
        .find(|jdk| (17..21).contains(&jdk.feature));
    let (Some((dir, processors, _)), Some(old)) = (setup(), old) else {
        return;
    };
    std::fs::write(dir.path().join("Z.java"), "class Z { }\n").unwrap();
    let path = processors.to_str().unwrap();
    let run = |flags: &[&str]| {
        std::fs::remove_dir_all(dir.path().join("out")).ok();
        let output = merapi(dir.path(), &old, &["--mode=ecj", "-17", "-d", "out"])
            .args(flags)
            .arg("Z.java")
            .output()
            .unwrap();
        let written = dir.path().join("out/Z.class").is_file();
        (output.status.success(), written, text(&output.stderr))
    };
    let (success, written, shown) = run(&["-cp", path, "-failOnWarning"]);
    assert!(success && written, "{shown}");
    assert!(
        shown.starts_with("Annotation processors are ignored: ") && shown.contains(path),
        "{shown}"
    );
    assert_eq!(
        run(&["-cp", path, "-proc:none"]),
        (true, true, String::new())
    );
    for flags in [
        &["-cp", path, "-processorpath", path][..],
        &[
            "-cp",
            path,
            "-processor",
            "org.merapi.testproc.GenProcessor",
        ],
        &["-cp", path, "-proc:only"],
    ] {
        let (success, written, shown) = run(flags);
        assert!(!success && !written, "{shown}");
        assert!(shown.contains("a JDK 21 or later is required"), "{shown}");
    }
}

#[test]
fn ecj_runs_the_processors_at_a_level_above_the_jdk() {
    let older = merapi_testkit::jdk::discover()
        .into_iter()
        .find(|jdk| (21..27).contains(&jdk.feature));
    let (Some((dir, processors, _)), Some(jdk)) = (setup(), older) else {
        return;
    };
    std::fs::write(dir.path().join("Z.java"), "class Z { }\n").unwrap();
    let output = merapi(dir.path(), &jdk, &["--mode=ecj", "-27", "-d", "out"])
        .args(["-processorpath", processors.to_str().unwrap(), "Z.java"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(dir.path().join("out/Z.class").is_file());
}

#[test]
fn ecj_keeps_the_order_of_the_edited_sources() {
    let Some((dir, processors, jdk)) = setup() else {
        return;
    };
    for (name, annotation) in [("First", "@org.merapi.testproc.Edit "), ("Second", "")] {
        std::fs::write(
            dir.path().join(format!("{name}.java")),
            format!("class {name} {{ {annotation}void m() {{ int unused = 1; }} }}\n"),
        )
        .unwrap();
    }
    let output = merapi(dir.path(), &jdk, &["--mode=ecj", "-21", "-d", "out", "-cp"])
        .arg(&processors)
        .args(["First.java", "Second.java"])
        .output()
        .unwrap();
    check(&output);
    let shown = text(&output.stderr);
    let at = |name: &str| shown.find(name).unwrap_or(usize::MAX);
    assert!(at("1. WARNING") < at("First.java (at line 1)"), "{shown}");
    assert!(at("First.java") < at("Second.java"), "{shown}");
}
