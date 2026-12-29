use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use merapi_testkit::Jdk;

const LIBRARY: &str = "package org.w3c.dom.xpath; public class XPathException extends RuntimeException { public static final short INVALID_EXPRESSION_ERR = 51; }\n";

const MAIN: &str = r#"
import org.w3c.dom.xpath.*;
public class Main {
    public static void main(String[] args) {
        System.out.println(XPathException.INVALID_EXPRESSION_ERR + " " + org.w3c.dom.xpath.XPathException.INVALID_EXPRESSION_ERR);
    }
}
"#;

const HIDDEN: &str = "class Hidden { org.w3c.dom.xpath.XPathEvaluator e; }\n";

const PROPRIETARY: &str = "class Proprietary { sun.misc.Unsafe u; }\n";

const CLASSIC: &[&str] = &["-source", "8", "-target", "8"];

const IGNORED: &[&str] = &["-source", "8", "-target", "8", "-XDignore.symbol.file=true"];

fn compile(jdk: &Jdk, mut command: Command, dir: &Path, args: &[&str]) -> Output {
    command
        .current_dir(dir)
        .env("JAVA_HOME", &jdk.home)
        .env_remove("CLASSPATH")
        .args(args)
        .output()
        .unwrap()
}

fn merapi(mode: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
    command.arg(mode);
    command
}

#[test]
fn hidden_packages_of_the_jdk_give_way_to_the_class_path() {
    let Some(jdk) = merapi_testkit::jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let dir = work.path();
    fs::create_dir(dir.join("lib")).unwrap();
    for (name, text) in [
        ("XPathException.java", LIBRARY),
        ("Main.java", MAIN),
        ("Hidden.java", HIDDEN),
        ("Proprietary.java", PROPRIETARY),
    ] {
        fs::write(dir.join(name), text).unwrap();
    }
    let library = &["--release", "8", "-d", "lib", "XPathException.java"];
    let output = compile(&jdk, Command::new(jdk.javac()), dir, library);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");

    let value = |command: Command, options: &[&str], out: &str| {
        let mut args = options.to_vec();
        args.extend(["-nowarn", "-cp", "lib", "-d", out, "Main.java"]);
        let output = compile(&jdk, command, dir, &args);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{out}: {errors}");
        let output = Command::new(jdk.java())
            .current_dir(dir)
            .args(["-cp", out, "Main"])
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        (
            text.trim().to_string(),
            fs::read(dir.join(out).join("Main.class")).unwrap(),
        )
    };
    for (options, expected) in [(CLASSIC, "51 51"), (IGNORED, "1 1")] {
        let javac = value(Command::new(jdk.javac()), options, "javac");
        let merapi = value(merapi("--mode=javac"), options, "merapi");
        assert_eq!(javac.0, expected, "{options:?}");
        assert!(javac == merapi, "{options:?}: {}", merapi.0);
    }
    assert_eq!(value(merapi("--mode=ecj"), CLASSIC, "ecj").0, "1 1");

    let raw = |command: Command, options: &[&str], source: &str| {
        let mut args = options.to_vec();
        args.extend(["-XDrawDiagnostics", "-d", "raw", source]);
        let output = compile(&jdk, command, dir, &args);
        let lines: Vec<String> = String::from_utf8_lossy(&output.stderr)
            .lines()
            .filter(|l| l.contains(".java:"))
            .map(str::to_string)
            .collect();
        (output.status.success(), lines)
    };
    for source in ["Hidden.java", "Proprietary.java"] {
        for options in [
            CLASSIC,
            IGNORED,
            &["-source", "21"],
            &["-source", "21", "-XDignore.symbol.file"],
        ] {
            let javac = raw(Command::new(jdk.javac()), options, source);
            let merapi = raw(merapi("--mode=javac"), options, source);
            assert_eq!(javac, merapi, "{source} {options:?}");
            if options == CLASSIC || options == IGNORED {
                assert_eq!(
                    javac.1.is_empty(),
                    options == IGNORED,
                    "{source} {options:?}"
                );
            }
        }
    }
}
