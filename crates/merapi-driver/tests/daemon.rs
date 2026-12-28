#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Daemons(PathBuf);

impl Daemons {
    fn new(root: &Path) -> Daemons {
        let dir = root.join("daemons");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .unwrap();
        Daemons(dir)
    }

    fn files(&self, ext: &str) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(&self.0)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == ext))
            .collect();
        found.sort();
        found
    }

    fn pids(&self) -> Vec<String> {
        self.files("pid")
            .iter()
            .filter_map(|p| std::fs::read_to_string(p).ok())
            .map(|s| s.trim().to_string())
            .collect()
    }

    fn kill(&self, signal: &str) {
        for pid in self.pids() {
            let _ = Command::new("kill")
                .args([signal, &pid])
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
}

impl Drop for Daemons {
    fn drop(&mut self) {
        self.kill("-TERM");
    }
}

fn jdk() -> Option<merapi_testkit::Jdk> {
    merapi_testkit::jdk::latest().filter(|j| j.feature >= 21)
}

fn merapi(dir: &Path, jdk: &merapi_testkit::Jdk, daemons: Option<&Daemons>) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command
        .current_dir(dir)
        .env("JAVA_HOME", &jdk.home)
        .env("MERAPI_CACHE_DIR", dir.join("cache"))
        .env_remove("CLASSPATH")
        .env_remove("JDK_JAVAC_OPTIONS")
        .env_remove("MERAPI_DAEMON");
    if let Some(daemons) = daemons {
        command
            .env("MERAPI_DAEMON", "1")
            .env("MERAPI_DAEMON_DIR", &daemons.0)
            .env("MERAPI_DAEMON_IDLE", "60");
    }
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn same(a: &Output, b: &Output) {
    assert_eq!(text(&a.stderr), text(&b.stderr));
    assert_eq!(text(&a.stdout), text(&b.stdout));
    assert_eq!(a.status.code(), b.status.code());
}

fn counting_processor(jdk: &merapi_testkit::Jdk, root: &Path, tag: &str) -> PathBuf {
    let src = root.join(format!("proc-{tag}-src"));
    let out = root.join(format!("proc-{tag}"));
    std::fs::create_dir_all(&src).unwrap();
    let file = src.join("Counter.java");
    std::fs::write(
        &file,
        format!(
            "import java.util.Set;\n\
             import javax.annotation.processing.*;\n\
             import javax.lang.model.SourceVersion;\n\
             import javax.lang.model.element.TypeElement;\n\
             import javax.tools.Diagnostic;\n\
             @SupportedAnnotationTypes(\"*\")\n\
             @SupportedOptions(\"sleep\")\n\
             public class Counter extends AbstractProcessor {{\n\
             static int count;\n\
             public SourceVersion getSupportedSourceVersion() {{ return SourceVersion.latestSupported(); }}\n\
             public synchronized void init(ProcessingEnvironment env) {{\n\
             super.init(env);\n\
             count++;\n\
             env.getMessager().printMessage(Diagnostic.Kind.NOTE, \"{tag} count=\" + count);\n\
             env.getMessager().printMessage(Diagnostic.Kind.NOTE, \"{tag} dirs \" + System.getProperty(\"user.dir\") + \" \" + new java.io.File(\"x\").getAbsolutePath() + \" \" + java.nio.file.Paths.get(\"x\").toAbsolutePath());\n\
             if (env.getOptions().containsKey(\"sleep\")) {{ try {{ Thread.sleep(30000); }} catch (InterruptedException e) {{ }} }}\n\
             System.err.println(\"{tag} stderr \" + System.getProperty(\"user.dir\").isEmpty());\n\
             }}\n\
             public boolean process(Set<? extends TypeElement> a, RoundEnvironment r) {{ return false; }}\n\
             }}\n"
        ),
    )
    .unwrap();
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&out)
        .arg(&file)
        .status()
        .unwrap();
    assert!(status.success());
    out
}

fn project(root: &Path, name: &str, body: &str) -> PathBuf {
    let dir = root.join(name);
    std::fs::create_dir_all(dir.join("src/p")).unwrap();
    std::fs::write(dir.join("src/p/A.java"), body).unwrap();
    dir
}

#[test]
fn output_and_exit_code_match_the_in_process_run() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let processor = counting_processor(&jdk, root.path(), "X");
    let dir = project(
        root.path(),
        "w",
        "package p;\npublic class A { java.util.List l = new java.util.ArrayList(); void m() { int x = \"s\"; } }\n",
    );
    let run = |daemons: Option<&Daemons>| {
        merapi(&dir, &jdk, daemons)
            .args(["--mode=javac", "-Xlint:all", "-processor", "Counter"])
            .arg("-processorpath")
            .arg(&processor)
            .arg("-cp")
            .arg(&processor)
            .arg("-d")
            .arg(dir.join("out"))
            .arg(dir.join("src/p/A.java"))
            .output()
            .unwrap()
    };
    let plain = run(None);
    assert_eq!(plain.status.code(), Some(1), "{}", text(&plain.stderr));
    assert!(text(&plain.stderr).contains("X count=1"));
    assert!(text(&plain.stderr).contains("X stderr false"));
    assert!(daemons.pids().is_empty());
    let cold = run(Some(&daemons));
    same(&plain, &cold);
    assert_eq!(daemons.pids().len(), 1);
    let warm = run(Some(&daemons));
    same(&plain, &warm);
    assert_eq!(daemons.pids().len(), 1);
    let version = |daemons: Option<&Daemons>| {
        merapi(&dir, &jdk, daemons)
            .arg("-version")
            .output()
            .unwrap()
    };
    same(&version(None), &version(Some(&daemons)));
}

#[test]
fn processors_do_not_leak_between_compilations() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let first = counting_processor(&jdk, root.path(), "first");
    let second = counting_processor(&jdk, root.path(), "second");
    let one = project(root.path(), "one", "package p;\npublic class A {}\n");
    let two = project(
        root.path(),
        "two",
        "package p;\npublic class A { int f; }\n",
    );
    let run = |dir: &Path, processor: &Path| {
        let output = merapi(dir, &jdk, Some(&daemons))
            .args(["--mode=javac", "-processor", "Counter"])
            .arg("-processorpath")
            .arg(processor)
            .arg("-cp")
            .arg(dir)
            .arg("-d")
            .arg(dir.join("out"))
            .arg(dir.join("src/p/A.java"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", text(&output.stderr));
        text(&output.stderr)
    };
    for _ in 0..2 {
        let a = run(&one, &first);
        assert!(a.contains("first count=1"), "{a}");
        assert!(!a.contains("second"), "{a}");
        let dirs = |dir: &Path| {
            let dir = &std::fs::canonicalize(dir).unwrap();
            let x = dir.join("x");
            format!("dirs {} {} {}", dir.display(), x.display(), x.display())
        };
        assert!(a.contains(&format!("first {}", dirs(&one))), "{a}");
        let b = run(&two, &second);
        assert!(b.contains(&format!("second {}", dirs(&two))), "{b}");
        assert!(b.contains("second count=1"), "{b}");
        assert!(!b.contains("first"), "{b}");
    }
    assert_eq!(daemons.pids().len(), 1);
    assert!(one.join("out/p/A.class").is_file());
    assert!(two.join("out/p/A.class").is_file());
}

#[test]
fn relative_paths_follow_each_working_directory() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let processor = counting_processor(&jdk, root.path(), "rel");
    let one = project(
        root.path(),
        "one",
        "package p;\npublic class A { int one; }\n",
    );
    let two = project(
        root.path(),
        "two",
        "package p;\npublic class A { int two; }\n",
    );
    let run = |dir: &Path, daemons: Option<&Daemons>| {
        merapi(dir, &jdk, daemons)
            .args([
                "--mode=javac",
                "-processor",
                "Counter",
                "-d",
                "out",
                "-cp",
                ".",
            ])
            .arg("-processorpath")
            .arg(&processor)
            .arg("src/p/A.java")
            .output()
            .unwrap()
    };
    for dir in [&one, &two, &one] {
        let plain = run(dir, None);
        let _ = std::fs::remove_dir_all(dir.join("out"));
        let served = run(dir, Some(&daemons));
        same(&plain, &served);
        assert!(dir.join("out/p/A.class").is_file());
    }
    assert!(!root.path().join("out").exists());
    assert_eq!(daemons.pids().len(), 2);
    let class = std::fs::read(two.join("out/p/A.class")).unwrap();
    assert!(class.windows(3).any(|w| w == b"two"));
}

#[test]
fn stale_or_broken_daemons_fall_back() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let dir = project(
        root.path(),
        "w",
        "package p;\npublic class A { int x = \"s\"; }\n",
    );
    let run = |daemons: Option<&Daemons>| {
        merapi(&dir, &jdk, daemons)
            .args(["--mode=javac", "-cp"])
            .arg(&dir)
            .arg("-d")
            .arg(dir.join("out"))
            .arg(dir.join("src/p/A.java"))
            .output()
            .unwrap()
    };
    let plain = run(None);
    assert_eq!(plain.status.code(), Some(1));
    same(&plain, &run(Some(&daemons)));
    let sockets = daemons.files("sock");
    assert_eq!(sockets.len(), 1);
    daemons.kill("-KILL");
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(sockets[0].exists());
    same(&plain, &run(Some(&daemons)));
    daemons.kill("-KILL");
    std::thread::sleep(std::time::Duration::from_millis(200));
    let _ = std::fs::remove_file(&sockets[0]);
    let listener = std::os::unix::net::UnixListener::bind(&sockets[0]).unwrap();
    let broken = std::thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            drop(stream);
        }
    });
    same(&plain, &run(Some(&daemons)));
    broken.join().unwrap();
    assert!(!sockets[0].exists());
}

#[test]
fn a_silent_daemon_is_left_after_the_ack_timeout() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let dir = project(
        root.path(),
        "w",
        "package p;\npublic class A { int x = \"s\"; }\n",
    );
    let run = |daemons: Option<&Daemons>| {
        merapi(&dir, &jdk, daemons)
            .args(["--mode=javac", "-cp"])
            .arg(&dir)
            .arg("-d")
            .arg(dir.join("out"))
            .arg(dir.join("src/p/A.java"))
            .output()
            .unwrap()
    };
    let plain = run(None);
    same(&plain, &run(Some(&daemons)));
    let socket = daemons.files("sock").remove(0);
    daemons.kill("-KILL");
    std::thread::sleep(std::time::Duration::from_millis(200));
    let _ = std::fs::remove_file(&socket);
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let silent = std::thread::spawn(move || listener.accept().map(|(stream, _)| stream));
    let started = std::time::Instant::now();
    same(&plain, &run(Some(&daemons)));
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert!(!socket.exists());
    drop(silent.join().unwrap());
}

#[cfg(target_os = "linux")]
#[test]
fn the_daemon_does_not_keep_the_client_descriptors() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let dir = project(root.path(), "w", "package p;\npublic class A {}\n");
    let mut fds = [0; 2];
    assert_eq!(unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) }, 0);
    let inherited = fds[1];
    let mut command = merapi(&dir, &jdk, Some(&daemons));
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(&mut command, move || {
            libc::fcntl(inherited, libc::F_SETFD, 0);
            Ok(())
        });
    }
    let status = command
        .args(["--mode=javac", "-cp"])
        .arg(&dir)
        .arg("-d")
        .arg(dir.join("out"))
        .arg(dir.join("src/p/A.java"))
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(daemons.pids().len(), 1);
    unsafe { libc::close(fds[1]) };
    let mut poll = libc::pollfd {
        fd: fds[0],
        events: libc::POLLIN,
        revents: 0,
    };
    assert_eq!(unsafe { libc::poll(&mut poll, 1, 5000) }, 1);
    let mut byte = [0u8; 1];
    assert_eq!(
        unsafe { libc::read(fds[0], byte.as_mut_ptr().cast(), 1) },
        0
    );
    unsafe { libc::close(fds[0]) };
}

#[cfg(target_os = "linux")]
#[test]
fn a_killed_client_stops_its_compilation() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let processor = counting_processor(&jdk, root.path(), "slow");
    let dir = project(root.path(), "w", "package p;\npublic class A {}\n");
    let mut client = merapi(&dir, &jdk, Some(&daemons))
        .args(["--mode=javac", "-Asleep", "-processor", "Counter"])
        .arg("-processorpath")
        .arg(&processor)
        .arg("-cp")
        .arg(&dir)
        .arg("-d")
        .arg(dir.join("out"))
        .arg(dir.join("src/p/A.java"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();
    while daemons.pids().is_empty() && started.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let pid = daemons.pids().remove(0);
    std::thread::sleep(std::time::Duration::from_secs(3));
    client.kill().unwrap();
    client.wait().unwrap();
    let proc_dir = PathBuf::from(format!("/proc/{pid}"));
    let started = std::time::Instant::now();
    while proc_dir.exists() && started.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(!proc_dir.exists());
    assert!(daemons.pids().is_empty());
    assert!(!dir.join("out/p/A.class").exists());
}

#[test]
fn per_process_vm_options_keep_the_forked_path() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let processor = counting_processor(&jdk, root.path(), "log");
    let dir = project(root.path(), "w", "package p;\npublic class A {}\n");
    let run = |daemons: Option<&Daemons>| {
        merapi(&dir, &jdk, daemons)
            .args(["--mode=javac", "-J-Xlog:os=info", "-processor", "Counter"])
            .arg("-processorpath")
            .arg(&processor)
            .arg("-cp")
            .arg(&dir)
            .arg("-d")
            .arg(dir.join("out"))
            .arg(dir.join("src/p/A.java"))
            .output()
            .unwrap()
    };
    let plain = run(None);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let served = run(Some(&daemons));
    assert!(served.status.success());
    assert!(
        text(&served.stdout).contains("[os]"),
        "{}",
        text(&served.stdout)
    );
    assert!(daemons.pids().is_empty());
}

#[test]
fn ecj_finds_the_processors_of_the_class_path() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let processor = counting_processor(&jdk, root.path(), "E");
    let services = processor.join("META-INF/services");
    std::fs::create_dir_all(&services).unwrap();
    std::fs::write(
        services.join("javax.annotation.processing.Processor"),
        "Counter\n",
    )
    .unwrap();
    let dir = project(root.path(), "w", "package p;\npublic class A { }\n");
    let run = |daemons: Option<&Daemons>, flags: &[&str]| {
        merapi(&dir, &jdk, daemons)
            .args(["--mode=ecj", "-21", "-cp"])
            .arg(&processor)
            .args(flags)
            .arg("-d")
            .arg(dir.join("out"))
            .arg(dir.join("src/p/A.java"))
            .output()
            .unwrap()
    };
    let plain = run(None, &[]);
    assert_eq!(plain.status.code(), Some(0), "{}", text(&plain.stderr));
    assert!(text(&plain.stderr).contains("E count=1"));
    same(&plain, &run(Some(&daemons), &[]));
    let warm = run(Some(&daemons), &[]);
    same(&plain, &warm);
    let none = run(Some(&daemons), &["-proc:none"]);
    same(&run(None, &["-proc:none"]), &none);
    assert!(!text(&none.stderr).contains("E count"));
}

#[test]
fn the_daemon_survives_code_that_is_nested_too_deeply() {
    let Some(jdk) = jdk() else {
        return;
    };
    let root = tempfile::tempdir().unwrap();
    let daemons = Daemons::new(root.path());
    let nested = |depth: usize| {
        format!(
            "package p; public class A {{ static int f(int i) {{ return i; }} int x = {}1{}; }}",
            "f(".repeat(depth),
            ")".repeat(depth)
        )
    };
    let dir = project(root.path(), "w", &nested(200_000));
    std::fs::write(dir.join("src/p/B.java"), nested(11_000).replace('A', "B")).unwrap();
    let run = |daemons: Option<&Daemons>, name: &str| {
        merapi(&dir, &jdk, daemons)
            .args(["--mode=javac", "-proc:none", "-d", "out"])
            .arg(format!("src/p/{name}.java"))
            .output()
            .unwrap()
    };
    let refused = run(None, "A");
    assert_eq!(refused.status.code(), Some(3), "{}", text(&refused.stderr));
    same(&refused, &run(Some(&daemons), "A"));
    let pids = daemons.pids();
    assert_eq!(pids.len(), 1);
    for _ in 0..2 {
        let compiled = run(Some(&daemons), "B");
        assert_eq!(
            compiled.status.code(),
            Some(0),
            "{}",
            text(&compiled.stderr)
        );
        same(&refused, &run(Some(&daemons), "A"));
    }
    assert_eq!(daemons.pids(), pids);
}
