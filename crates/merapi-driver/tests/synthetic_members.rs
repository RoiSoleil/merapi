use std::path::Path;
use std::process::Command;

use merapi_classfile::write::{ClassBuilder, CodeBuilder, LocalKind};
use merapi_classfile::{Opcode, access, version};
use merapi_testkit::jdk;

fn write_class(root: &Path, name: &str, mut b: ClassBuilder) {
    let path = root.join("lib").join(format!("{name}.class"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b.to_bytes().unwrap()).unwrap();
}

fn library(root: &Path) {
    let mut timers = ClassBuilder::new(
        version::JAVA_8,
        access::PUBLIC | access::INTERFACE | access::ABSTRACT,
        "p/Timers",
        Some("java/lang/Object"),
    );
    timers.add_method(
        access::PUBLIC | access::ABSTRACT | access::SYNTHETIC,
        "p$Timers$$super$aroundPreRestart",
        "(Ljava/lang/Throwable;)V",
    );
    timers.add_method(access::PUBLIC | access::ABSTRACT, "timers", "()I");
    write_class(root, "p/Timers", timers);

    let mut base = ClassBuilder::new(
        version::JAVA_8,
        access::PUBLIC | access::SUPER | access::ABSTRACT,
        "p/WithTimers",
        Some("java/lang/Object"),
    );
    let iface = base.pool.class("p/Timers");
    base.interfaces.push(iface);
    let mut init = CodeBuilder::new();
    init.load(LocalKind::Reference, 0);
    let object_init = base.pool.method_ref("java/lang/Object", "<init>", "()V");
    init.constant(Opcode::Invokespecial, object_init);
    init.op(Opcode::Return);
    base.add_method(access::PUBLIC, "<init>", "()V")
        .set_code(init);
    let mut accessor = CodeBuilder::new();
    accessor.op(Opcode::Return);
    base.add_method(
        access::PUBLIC | access::SYNTHETIC,
        "p$Timers$$super$aroundPreRestart",
        "(Ljava/lang/Throwable;)V",
    )
    .set_code(accessor);
    let mut timers_impl = CodeBuilder::new();
    timers_impl.op(Opcode::Iconst0);
    timers_impl.op(Opcode::Ireturn);
    base.add_method(access::PUBLIC, "timers", "()I")
        .set_code(timers_impl);
    write_class(root, "p/WithTimers", base);
}

#[test]
fn synthetic_abstract_class_file_methods_are_not_members() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    library(root);
    std::fs::write(
        root.join("Main.java"),
        "public final class Main extends p.WithTimers {\n    public static void main(String[] args) {\n        p.Timers lambda = () -> 3;\n        System.out.println(new Main().timers() + lambda.timers());\n    }\n}\n",
    )
    .unwrap();
    let run = |command: &mut Command, out: &str| {
        command
            .current_dir(root)
            .args(["-d", out, "-cp", "lib", "Main.java"])
            .output()
            .unwrap()
    };
    let expected = run(&mut Command::new(jdk.javac()), "javac-out");
    let actual = run(
        Command::new(env!("CARGO_BIN_EXE_merapi"))
            .arg("--mode=javac")
            .env("JAVA_HOME", &jdk.home),
        "merapi-out",
    );
    assert!(
        expected.status.success(),
        "{}",
        String::from_utf8_lossy(&expected.stderr)
    );
    assert_eq!(expected.status.code(), actual.status.code());
    assert_eq!(
        String::from_utf8_lossy(&expected.stderr),
        String::from_utf8_lossy(&actual.stderr)
    );
}
