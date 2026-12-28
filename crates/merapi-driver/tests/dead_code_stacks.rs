use std::fs;
use std::process::Command;

use merapi_testkit::jdk;

const SOURCE: &str = r#"
public class Main {
    static int count;
    static Object locked = new Object();
    static void leave() { try { return; } catch (RuntimeException e) { } }
    static void use() { try { return; } catch (RuntimeException e) { System.out.println("x" + e); } }
    static void two() { try { return; } catch (IllegalStateException e) { } catch (Error e) { count++; } }
    static void after() { try { return; } catch (Error e) { long a = 1; double b = 2; count += (int) (a + b); } }
    static void locks() { synchronized (locked) { return; } }
    static void block() { { try { return; } catch (Error e) { } } }
    static long wide() { try { return 1L; } catch (Error e) { return 2L; } }
    Main() { try { return; } catch (RuntimeException e) { throw e; } }
    static { try { count = 1; } catch (Error e) { } }
    static class Finals { static void run() { try { return; } catch (Error e) { } finally { } } }
    static class Nested { static void run() { try { try { return; } catch (Error e) { } } catch (RuntimeException e) { } } }
    static class Empty { static { try { } catch (RuntimeException e) { } } }

    public static void main(String[] args) {
        leave();
        use();
        two();
        Nested.run();
        Finals.run();
        after();
        locks();
        block();
        new Main();
        new Empty();
        Runnable lambda = () -> { try { return; } catch (RuntimeException e) { } };
        lambda.run();
        System.out.println("ok " + wide() + " " + count);
    }
}
"#;

#[test]
fn handlers_without_a_range_keep_their_stack() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("Main.java");
    fs::write(&source, SOURCE).unwrap();
    let javac = work.path().join("javac");
    let status = Command::new(jdk.javac())
        .arg("-d")
        .arg(&javac)
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());
    for options in [&["--mode=javac"][..], &["--mode=ecj", "-21"]] {
        let classes = work.path().join(options[0]);
        let status = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .env("JAVA_HOME", &jdk.home)
            .args(options)
            .arg("-d")
            .arg(&classes)
            .arg(&source)
            .status()
            .unwrap();
        assert!(status.success(), "{options:?}");
        let output = Command::new(jdk.java())
            .args(["-Xverify:all", "-cp"])
            .arg(&classes)
            .arg("Main")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        let text = String::from_utf8_lossy(&output.stdout);
        assert_eq!(text.trim(), "ok 1 1", "{options:?}: {errors}");
        if options.len() == 1 {
            let read = |root: &std::path::Path| fs::read(root.join("Main.class")).unwrap();
            assert!(read(&classes) == read(&javac), "Main.class differs");
        }
    }
}
