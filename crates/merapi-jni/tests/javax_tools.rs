use std::path::{Path, PathBuf};
use std::process::Command;

fn library_name() -> &'static str {
    if cfg!(windows) {
        "merapi_jni.dll"
    } else if cfg!(target_os = "macos") {
        "libmerapi_jni.dylib"
    } else {
        "libmerapi_jni.so"
    }
}

fn library() -> Option<PathBuf> {
    let name = library_name();
    let exe = std::env::current_exe().ok()?;
    let deps = exe.parent()?;
    [deps.join(name), deps.parent()?.join(name)]
        .into_iter()
        .filter(|p| p.is_file())
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

fn build_library() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("jni");
    let output = Command::new(env!("CARGO"))
        .args(["build", "-p", "merapi-jni", "--lib", "--target-dir"])
        .arg(&dir)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let path = dir.join("debug").join(library_name());
    assert!(path.is_file(), "{} is missing", path.display());
    path
}

fn section<'a>(output: &'a str, label: &str) -> &'a str {
    let start = output.find(&format!("== {label}\n")).expect(label);
    let rest = &output[start..];
    let end = rest[3..].find("== ").map_or(rest.len(), |i| i + 3);
    rest[label.len() + 4..end].trim_end()
}

#[test]
fn merapi_through_javax_tools() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    assert!(
        !merapi_jni::API_JAR.is_empty(),
        "built without merapi-api.jar"
    );
    let library = library().unwrap_or_else(build_library);
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src").join("p");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("Hello.java"),
        "package p;\n\npublic class Hello {\n    public static void main(String[] args) {\n        System.out.println(\"hi\");\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Bad.java"),
        "package p;\n\nclass Bad {\n\tint f() {\n\t\treturn missing;\n\t}\n\n    String g() {\n        return 1;\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Gen.java"),
        "package p;\n\nclass Gen {\n    <X> void m(X t) {\n        String s = t;\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Clash.java"),
        "package p;\n\nclass Clash {\n    static class List {}\n    java.util.List<String> l = new List();\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Use.java"),
        "package p;\n\nclass Use {\n    q.Dep dep;\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Enc.java"),
        b"package p;\n\nclass Enc {\n    String s = \"\xe9t\xe9\";\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("Rem.java"),
        "package p;\n\nclass Rem {\n    Object o = new Integer(1);\n}\n",
    )
    .unwrap();
    let dep = dir.path().join("dep");
    std::fs::create_dir_all(dep.join("q")).unwrap();
    std::fs::write(
        dep.join("q").join("Dep.java"),
        "package q;\npublic class Dep {}\n",
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(dir.path().join("lib"))
        .arg(dep.join("q").join("Dep.java"))
        .status()
        .unwrap();
    assert!(status.success());
    let check = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ToolsCheck.java");
    let classes = dir.path().join("check");
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&classes)
        .arg(&check)
        .status()
        .unwrap();
    assert!(status.success());
    let separator = if cfg!(windows) { ";" } else { ":" };
    let output = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(format!(
            "{}{separator}{}",
            merapi_jni::API_JAR,
            classes.display()
        ))
        .arg(format!("-Dmerapi.library={}", library.display()))
        .arg("ToolsCheck")
        .arg(dir.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.starts_with("tool true\n"), "{stdout}");
    let merapi = section(&stdout, "merapi");
    let javac = section(&stdout, "javac");
    assert_eq!(merapi, javac, "{stdout}");
    assert_eq!(
        section(&stdout, "named"),
        "named true false\nnamed true true\nnamed true false\nnamed true rejected\nnamed true rejected",
        "{stdout}"
    );
    let sep = std::path::MAIN_SEPARATOR;
    assert!(
        merapi.contains(&format!(
            "message [incompatible types: X cannot be converted to java.lang.String]\n\
             string [SRC{sep}p{sep}Gen.java:5: error: incompatible types: X cannot be converted to java.lang.String\n        String s = t;\n                   ^]\n"
        )),
        "{merapi}"
    );
    assert!(
        merapi.contains(
            "message [incompatible types: p.Clash.List cannot be converted to java.util.List<java.lang.String>]\n"
        ),
        "{merapi}"
    );
    assert!(merapi.contains("hello true true"));
    assert!(merapi.contains("memory true true"));
    assert!(merapi.contains("bogus rejected: error: invalid flag: -bogus\n"));
    assert!(!merapi.contains("bogus accepted by getTask"));
    assert!(merapi.contains("use true"));
    assert!(merapi.contains("enc true"));
    assert!(merapi.contains(" Rem.java "), "{merapi}");
    assert!(
        merapi.contains("MANDATORY_WARNING Rem.java 4:16"),
        "{merapi}"
    );
    assert!(merapi.contains("argfile proc 0"), "{merapi}");
    assert!(merapi.contains("path task true 0"), "{merapi}");
    assert!(
        merapi.contains("path run 1\nwarning: [path] bad path element \"MISSING\""),
        "{merapi}"
    );
    assert!(merapi.contains("ERROR Bad.java 5:24 @44"), "{merapi}");
    assert!(merapi.contains("release extdirs true\n"), "{merapi}");
    assert!(merapi.contains("release bootclasspath true\n"), "{merapi}");
    assert!(
        merapi.contains(
            "release source rejected: error: option --source cannot be used together with --release\n"
        ),
        "{merapi}"
    );
}

#[test]
fn processors_run_in_the_calling_jvm() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    assert!(
        !merapi_jni::API_JAR.is_empty(),
        "built without merapi-api.jar"
    );
    let library = library().unwrap_or_else(build_library);
    let dir = tempfile::tempdir().unwrap();
    let processors = dir.path().join("processors");
    let sources = merapi_testkit::processors::root().join("src/org/merapi/testproc");
    let status = Command::new(jdk.javac())
        .args([
            "-proc:none",
            "--add-exports",
            "jdk.compiler/com.sun.tools.javac.comp=ALL-UNNAMED",
            "-d",
        ])
        .arg(&processors)
        .arg(sources.join("Gen.java"))
        .arg(sources.join("GenProcessor.java"))
        .arg(sources.join("InternalPlugin.java"))
        .arg(sources.join("TagProcessor.java"))
        .status()
        .unwrap();
    assert!(status.success());
    let services = processors.join("META-INF/services");
    std::fs::create_dir_all(&services).unwrap();
    std::fs::write(
        services.join("javax.annotation.processing.Processor"),
        "org.merapi.testproc.GenProcessor\n",
    )
    .unwrap();
    std::fs::write(
        services.join("com.sun.source.util.Plugin"),
        "org.merapi.testproc.InternalPlugin\n",
    )
    .unwrap();
    let check = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/AttachCheck.java");
    let classes = dir.path().join("check");
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&classes)
        .arg(&check)
        .status()
        .unwrap();
    assert!(status.success());
    let separator = if cfg!(windows) { ";" } else { ":" };
    let run = |attach: bool| {
        let output = Command::new(jdk.java())
            .arg("-XX:-UsePerfData")
            .arg("-cp")
            .arg(format!(
                "{}{separator}{}",
                merapi_jni::API_JAR,
                classes.display()
            ))
            .arg(format!("-Dmerapi.library={}", library.display()))
            .arg(format!("-Dmerapi.attach={attach}"))
            .env("MERAPI_CACHE_DIR", dir.path().join("cache"))
            .env("MERAPI_NATIVE_DEBUG", "1")
            .arg("AttachCheck")
            .arg(dir.path().join(format!("work-{attach}")))
            .arg(&processors)
            .arg(merapi_jni::API_JAR)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        assert!(
            output.status.success(),
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        stdout
    };
    let attached = run(true);
    for label in [
        "first",
        "parallel0",
        "parallel1",
        "parallel2",
        "parallel3",
        "realm",
    ] {
        assert!(
            attached.contains(&format!(
                "{label} 0 true true Note: {label} | Note: thread merapi-host\n"
            )),
            "{attached}"
        );
    }
    assert!(attached.contains("out kept true\n"), "{attached}");
    assert!(attached.contains("loader true\n"), "{attached}");
    assert!(attached.contains("task true true\n"), "{attached}");
    assert!(
        attached.contains("diagnostic WARNING A.java 4 warned A\n"),
        "{attached}"
    );
    assert!(
        attached.contains("plugin false false true IllegalAccessError\n"),
        "{attached}"
    );
    assert!(
        attached.contains(
            "probe0 true true false true true probe1 true true false true true probeSourcepath true true false true true cache true manifest true link true\n"
        ),
        "{attached}"
    );
    assert!(
        attached.contains(
            "probeSourcepath true true false true true cache true manifest true link true\n"
        ),
        "{attached}"
    );
    let copies: Vec<_> = std::fs::read_dir(dir.path().join("cache").join("jni"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        copies.len() == 1 && copies[0].ends_with("-copies"),
        "{copies:?}"
    );
    let delegated = run(false);
    assert!(
        delegated.contains("first 0 true true Note: first | Note: thread main\n"),
        "{delegated}"
    );
    assert!(
        delegated.contains("plugin false false true IllegalAccessError\n"),
        "{delegated}"
    );
}

#[test]
fn javac_fallback_is_reported() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    let library = library().unwrap_or_else(build_library);
    let processors = merapi_testkit::processors::shared().expect("test processors");
    let dir = tempfile::tempdir().unwrap();
    let check = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/FallbackCheck.java");
    let classes = dir.path().join("check");
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&classes)
        .arg(&check)
        .status()
        .unwrap();
    assert!(status.success());
    let separator = if cfg!(windows) { ";" } else { ":" };
    let mut java = Command::new(jdk.java());
    java.arg("-XX:-UsePerfData");
    for package in ["code", "processing", "tree", "util"] {
        java.arg(format!(
            "--add-exports=jdk.compiler/com.sun.tools.javac.{package}=ALL-UNNAMED"
        ));
    }
    let output = java
        .arg("-cp")
        .arg(format!(
            "{}{separator}{}",
            merapi_jni::API_JAR,
            classes.display()
        ))
        .arg(format!("-Dmerapi.library={}", library.display()))
        .env("MERAPI_CACHE_DIR", dir.path().join("cache"))
        .arg("FallbackCheck")
        .arg(dir.path().join("work"))
        .arg(&processors)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let note = "the changes annotation processors made to ";
    let reason = "Odd.java cannot be compiled by Merapi (";
    assert!(
        stdout.contains(&format!("run 0 true\nNote: {note}")),
        "{stdout}"
    );
    assert!(stdout.contains("task true true\n"), "{stdout}");
    assert!(
        stdout.contains(&format!("diagnostic NOTE M0135 {note}")),
        "{stdout}"
    );
    assert_eq!(stdout.matches(reason).count(), 2, "{stdout}");
}

const LOADER_PROBE: &str = r#"package q;

import java.io.InputStream;
import java.util.Set;
import java.util.concurrent.CyclicBarrier;
import java.util.concurrent.atomic.AtomicInteger;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.annotation.processing.SupportedOptions;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;

@SupportedAnnotationTypes("*")
@SupportedOptions({"late", "wait", "hold", "after"})
public final class Probe extends AbstractProcessor {
    private static final AtomicInteger COUNT = new AtomicInteger();

    @Override
    public SourceVersion getSupportedSourceVersion() {
        return SourceVersion.latestSupported();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment round) {
        if (round.processingOver()) {
            return false;
        }
        try (InputStream in = Probe.class.getResourceAsStream("version.txt")) {
            String version = new String(in.readAllBytes());
            Probe.class.getResource("version.txt").openStream().close();
            if (processingEnv.getOptions().containsKey("wait")) {
                ((CyclicBarrier) System.getProperties().get("probe.barrier")).await();
            }
            if (processingEnv.getOptions().containsKey("hold")) {
                CyclicBarrier barrier = (CyclicBarrier) System.getProperties().get("probe.barrier");
                try (InputStream held = Probe.class.getResource("version.txt").openStream()) {
                    barrier.await();
                    barrier.await();
                    version = new String(held.readAllBytes());
                }
            }
            if (processingEnv.getOptions().containsKey("after")) {
                System.getProperties().put("probe.after", (Runnable) () -> Late.check(null));
            }
            if (processingEnv.getOptions().containsKey("late")) {
                Late.check(Probe.class.getResource("/q/version.txt").toString());
            }
            processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE, "probe " + version + " "
                    + COUNT.incrementAndGet() + " " + Probe.class.getPackage().getImplementationVersion());
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
        return false;
    }
}

final class Late {
    static void check(String url) {
        String source = Late.class.getProtectionDomain().getCodeSource().getLocation().toString();
        if (!url.equals("jar:" + source + "!/q/version.txt")) {
            throw new IllegalStateException(url + " " + source);
        }
    }
}
"#;

#[test]
fn processor_jars_can_be_replaced_between_compilations() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    let library = library().unwrap_or_else(build_library);
    let dir = tempfile::tempdir().unwrap();
    let probe = dir.path().join("Probe.java");
    std::fs::write(&probe, LOADER_PROBE).unwrap();
    let processors = dir.path().join("processors");
    let classes = dir.path().join("check");
    let check = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/LoaderFilesCheck.java");
    for (to, source) in [(&processors, &probe), (&classes, &check)] {
        let status = Command::new(jdk.javac())
            .args(["-proc:none", "-d"])
            .arg(to)
            .arg(source)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let separator = if cfg!(windows) { ";" } else { ":" };
    for (mode, reused) in [("all", "true"), ("off", "false")] {
        let work = dir.path().join(mode);
        std::fs::create_dir_all(&work).unwrap();
        let output = Command::new(jdk.java())
            .arg("-XX:-UsePerfData")
            .arg("-cp")
            .arg(format!(
                "{}{separator}{}",
                merapi_jni::API_JAR,
                classes.display()
            ))
            .arg(format!("-Dmerapi.library={}", library.display()))
            .arg(format!("-Dmerapi.processor-loaders={mode}"))
            .env("MERAPI_CACHE_DIR", dir.path().join("cache"))
            .arg("LoaderFilesCheck")
            .arg(&work)
            .arg(&processors)
            .arg(reused)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
        assert!(
            output.status.success() && stdout.ends_with("done\n"),
            "{mode}\n{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    dir.close().unwrap();
}

const LOMBOK_PROCESSOR: &str = r#"package lombok.launch;

import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;

class AnnotationProcessorHider {
    @SupportedAnnotationTypes("*")
    public static class AnnotationProcessor extends AbstractProcessor {
        private static int count;

        @Override
        public SourceVersion getSupportedSourceVersion() {
            return SourceVersion.latestSupported();
        }

        @Override
        public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment round) {
            if (round.processingOver()) {
                processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE, "lombok " + ++count);
            }
            return false;
        }
    }
}
"#;

const SPY_PROCESSOR: &str = r#"package spy;

import java.io.Writer;
import java.util.Collections;
import java.util.ServiceLoader;
import java.util.Set;
import javax.annotation.processing.AbstractProcessor;
import javax.annotation.processing.Processor;
import javax.annotation.processing.RoundEnvironment;
import javax.annotation.processing.SupportedAnnotationTypes;
import javax.lang.model.SourceVersion;
import javax.lang.model.element.TypeElement;
import javax.tools.Diagnostic;

@SupportedAnnotationTypes("*")
public class Spy extends AbstractProcessor {
    @Override
    public SourceVersion getSupportedSourceVersion() {
        return SourceVersion.latestSupported();
    }

    @Override
    public boolean process(Set<? extends TypeElement> annotations, RoundEnvironment round) {
        if (round.processingOver() || round.getRootElements().stream().anyMatch(e -> e.toString().equals("g.Generated"))) {
            return false;
        }
        String service = "META-INF/services/javax.annotation.processing.Processor";
        String hider = "lombok.launch.AnnotationProcessorHider";
        ClassLoader loader = Spy.class.getClassLoader();
        StringBuilder text = new StringBuilder("spy");
        try (Writer out = processingEnv.getFiler().createSourceFile("g.Generated").openWriter()) {
            for (Processor processor : ServiceLoader.load(Processor.class, loader)) {
                text.append(' ').append(processor.getClass().getName());
            }
            Class<?> type = Class.forName(hider + "$AnnotationProcessor", true, loader);
            text.append(' ').append(Collections.list(loader.getResources(service)));
            text.append(' ').append(Collections.list(type.getClassLoader().getResources(service)));
            text.append(' ').append(type.getResource("AnnotationProcessorHider.class"));
            text.append(' ').append(type.getProtectionDomain().getCodeSource().getLocation());
            text.append(' ').append(type.getNestHost() == Class.forName(hider, false, loader));
            text.append(' ').append(type.getPackage().equals(Class.forName(hider, false, loader).getPackage()));
            try {
                Class.forName("lombok.launch.Absent", false, loader);
            } catch (ClassNotFoundException e) {
                text.append(' ').append(e.getMessage());
            }
            out.write("package g; class Generated {}");
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
        processingEnv.getMessager().printMessage(Diagnostic.Kind.NOTE, text);
        return false;
    }
}
"#;

#[test]
fn lombok_is_reused_beside_other_processors() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    let library = library().unwrap_or_else(build_library);
    let dir = tempfile::tempdir().unwrap();
    let hider = dir.path().join("AnnotationProcessorHider.java");
    std::fs::write(&hider, LOMBOK_PROCESSOR).unwrap();
    let spy = dir.path().join("Spy.java");
    std::fs::write(&spy, SPY_PROCESSOR).unwrap();
    let processors = dir.path().join("processors");
    let classes = dir.path().join("check");
    let check = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/LombokLoaderCheck.java");
    for (to, sources) in [(&processors, vec![&hider, &spy]), (&classes, vec![&check])] {
        let status = Command::new(jdk.javac())
            .args(["-proc:none", "-d"])
            .arg(to)
            .args(sources)
            .status()
            .unwrap();
        assert!(status.success());
    }
    let separator = if cfg!(windows) { ";" } else { ":" };
    let output = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(format!(
            "{}{separator}{}",
            merapi_jni::API_JAR,
            classes.display()
        ))
        .arg(format!("-Dmerapi.library={}", library.display()))
        .env("MERAPI_CACHE_DIR", dir.path().join("cache"))
        .arg("LombokLoaderCheck")
        .arg(dir.path())
        .arg(&processors)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.trim_end() == "done",
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    dir.close().unwrap();
}

#[test]
fn annotated_rounds_do_not_leak_between_compilations() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    let library = library().unwrap_or_else(build_library);
    let dir = tempfile::tempdir().unwrap();
    let work = if cfg!(windows) {
        dir.path().to_path_buf()
    } else {
        dir.path().canonicalize().unwrap()
    };
    let check = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/AnnotatedCheck.java");
    let status = Command::new(jdk.javac())
        .args(["-proc:none", "-d"])
        .arg(work.join("check"))
        .arg(check)
        .status()
        .unwrap();
    assert!(status.success());
    let separator = if cfg!(windows) { ";" } else { ":" };
    let output = Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("-cp")
        .arg(format!(
            "{}{separator}{}",
            merapi_jni::API_JAR,
            work.join("check").display()
        ))
        .arg(format!("-Dmerapi.library={}", library.display()))
        .env("MERAPI_CACHE_DIR", work.join("cache"))
        .arg("AnnotatedCheck")
        .arg(&work)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n");
    assert!(
        output.status.success() && stdout.ends_with("[true, true, false, true, true]\ndone\n"),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    dir.close().unwrap();
}

#[test]
fn the_calling_jvm_survives_deep_code() {
    let Some(jdk) = merapi_testkit::jdk::latest().filter(|j| j.feature >= 21) else {
        return;
    };
    let library = library().unwrap_or_else(build_library);
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    for (name, depth) in [("Deep", 11_000), ("Deeper", 200_000)] {
        write(
            &format!("{name}.java"),
            &format!(
                "class {name} {{ static int f(int i) {{ return i; }} int x = {}1{}; }}\n",
                "f(".repeat(depth),
                ")".repeat(depth)
            ),
        );
    }
    write("Fine.java", "class Fine { }\n");
    write(
        "Main.java",
        r#"import java.io.*;
import java.util.*;
import javax.tools.*;

public class Main {
    public static void main(String[] args) throws Exception {
        JavaCompiler compiler = null;
        for (JavaCompiler c : ServiceLoader.load(JavaCompiler.class)) {
            if (c.getClass().getName().startsWith("org.merapi.")) {
                compiler = c;
            }
        }
        StandardJavaFileManager files = compiler.getStandardFileManager(null, null, null);
        for (String name : new String[] { "Deeper", "Fine", "Deep", "Deeper", "Fine" }) {
            StringWriter out = new StringWriter();
            DiagnosticCollector<JavaFileObject> listener = new DiagnosticCollector<>();
            boolean ok = compiler.getTask(out, files, listener, List.of("-proc:none", "-d", "out"), null,
                    files.getJavaFileObjects(name + ".java")).call();
            String text = out.toString();
            System.out.println(name + " " + ok + " " + listener.getDiagnostics().size() + " "
                    + text.startsWith("An exception has occurred in the compiler (") + " "
                    + text.contains("java.lang.StackOverflowError"));
        }
        ByteArrayOutputStream err = new ByteArrayOutputStream();
        int code = compiler.run(null, null, err, "-proc:none", "-d", "out", "Deeper.java");
        System.out.println(code + " " + err.toString().contains("The system is out of resources."));
        Thread.sleep(500);
        System.out.println("alive");
    }
}
"#,
    );
    let output = Command::new(jdk.home.join("bin").join("java"))
        .current_dir(dir.path())
        .arg(format!("-Dmerapi.library={}", library.display()))
        .arg("-cp")
        .arg(merapi_jni::API_JAR)
        .arg("Main.java")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        "Deeper false 0 true true\nFine true 0 false false\nDeep true 0 false false\n\
         Deeper false 0 true true\nFine true 0 false false\n3 true\nalive\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
