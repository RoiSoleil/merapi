use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_testkit::jdk;

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "java") {
            out.push(path);
        }
    }
}

fn runs(name: &str, modes: &[&str]) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ecj_execution");
    let case = root.join(name);
    let mut files = Vec::new();
    sources(&case, &mut files);
    files.sort_by_key(|f| f.to_string_lossy().replace("\\", "/"));
    let expected = std::fs::read_to_string(case.join("expected.txt")).unwrap();
    let options = std::fs::read_to_string(case.join("options")).unwrap_or_default();
    for mode in modes {
        let work = tempfile::tempdir().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command.arg(format!("--mode={mode}"));
        if *mode == "ecj" {
            let options = options.split_whitespace().collect::<Vec<_>>();
            if !options
                .iter()
                .any(|option| *option == "--release" || *option == "-source")
            {
                command.arg("-21");
            }
            command.args(options);
        }
        let output = command
            .args(["-nowarn", "-proc:none", "-d"])
            .arg(work.path())
            .args(&files)
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        let proceeds = options.contains("-proceedOnError");
        assert_eq!(output.status.success(), !proceeds, "{name} {mode}: {text}");
        let run = Command::new(jdk.java())
            .arg("-cp")
            .arg(work.path())
            .arg("Main")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
        let errors = String::from_utf8_lossy(&run.stderr);
        assert_eq!(shown, expected, "{name} {mode}: {text}{errors}");
    }
}

#[test]
fn suppressed_optional_errors_do_not_stop_the_compilation() {
    runs("suppressed_errors", &["ecj"]);
}

#[test]
fn final_abstract_types_load() {
    runs("abstract_final", &["ecj"]);
}

#[test]
fn unresolved_imports_keep_the_methods() {
    runs("unresolved_imports", &["ecj"]);
    runs("fatal_imports", &["ecj"]);
}

#[test]
fn a_unit_whose_package_collides_with_a_type_has_no_class() {
    runs("package_collision", &["ecj"]);
    runs("type_collision", &["ecj"]);
}

#[test]
fn members_with_an_unresolved_parameterized_type_are_dropped() {
    runs("unresolved_parameters", &["ecj"]);
}

#[test]
fn fields_of_a_bound_are_read_through_the_bound() {
    runs("inherited_field", &["ecj"]);
}

#[test]
fn lambdas_have_the_visible_type_of_an_intersection() {
    runs("intersection_lambda", &["ecj"]);
}

#[test]
fn references_with_a_captured_intersection_parameter_run() {
    runs("captured_reference", &["ecj", "javac"]);
}

#[test]
fn early_lambdas_read_constants_of_the_outer_instance() {
    runs("early_constant", &["ecj", "javac"]);
}

#[test]
fn null_receivers_have_the_message_of_ecj() {
    runs("null_receivers", &["ecj"]);
}

#[test]
fn accessors_that_fail_in_field_initializers_give_match_exceptions() {
    runs("record_accessors", &["ecj"]);
}

#[test]
fn lambdas_are_deserialized_by_their_instantiated_type() {
    runs("lambda_deserialization", &["ecj"]);
}

#[test]
fn annotations_of_the_receiver_are_written_once() {
    runs("receiver_annotations", &["ecj", "javac"]);
}

#[test]
fn local_classes_take_the_innermost_compatible_instance() {
    runs("local_class_outer", &["ecj"]);
}

#[test]
fn the_first_class_path_entry_wins_over_a_newer_source() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    for dir in ["first", "second", "both"] {
        std::fs::create_dir(root.join(dir)).unwrap();
    }
    let source = |n: u32| format!("public class X {{ public static final int N = {n}; }}\n");
    let merapi = |mode: &str, out: &str, args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .current_dir(root)
            .args([
                &format!("--mode={mode}"),
                "-proc:none",
                "-nowarn",
                "-d",
                out,
            ])
            .args(args)
            .env("JAVA_HOME", &jdk.home)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{text}");
    };
    std::fs::write(root.join("X.java"), source(1)).unwrap();
    merapi("ecj", "first", &["-21", "X.java"]);
    merapi("ecj", "both", &["-21", "X.java"]);
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    for class in ["first/X.class", "both/X.class"] {
        let file = std::fs::File::options()
            .write(true)
            .open(root.join(class))
            .unwrap();
        file.set_modified(old).unwrap();
    }
    std::fs::write(root.join("second/X.java"), source(2)).unwrap();
    std::fs::write(root.join("both/X.java"), source(2)).unwrap();
    let main =
        "public class Main { public static void main(String[] a) { System.out.print(X.N); } }\n";
    std::fs::write(root.join("Main.java"), main).unwrap();
    let path = |entries: &[&str]| {
        std::env::join_paths(entries)
            .unwrap()
            .into_string()
            .unwrap()
    };
    for (mode, entries, expected) in [
        ("ecj", &["first", "second"][..], "1"),
        ("ecj", &["second", "first"][..], "2"),
        ("ecj", &["both"][..], "2"),
        ("javac", &["first", "second"][..], "2"),
    ] {
        let out = tempfile::tempdir_in(root).unwrap();
        let out = out.path().to_str().unwrap();
        merapi(mode, out, &["-cp", &path(entries), "Main.java"]);
        let run = Command::new(jdk.java())
            .args(["-cp", out, "Main"])
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&run.stdout);
        assert_eq!(shown, expected, "{mode} {entries:?}");
    }
}

#[test]
fn explicit_type_arguments_compare_the_declared_signatures() {
    runs("explicit_type_arguments", &["ecj"]);
}

#[test]
fn local_classes_of_early_lambdas_do_not_capture_this() {
    runs("early_local_class", &["ecj"]);
}
