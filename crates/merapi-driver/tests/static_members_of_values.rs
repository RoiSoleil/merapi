use std::fs;
use std::process::Command;

use merapi_testkit::jdk;

const SOURCE: &str = r#"
public class Main {
    static class Base { static int count; static final int LIMIT = 9; }
    static class Sub extends Base {
        static final int K = 2;
        static final String TEXT = "k";
        static int s = 3;
        static Object object = "x";
        static int[] array = {1};
        static int m() { return 4; }
        static void v() { }
    }
    static class Holder<T extends Base> {
        T value;
        T[] values;
        int calls;
        T get() { calls++; return value; }
    }
    static class User extends Holder<Sub> {
        Object field(int form) {
            switch (form) {
                case 0: return value.K;
                case 1: return this.value.K;
                case 2: return super.value.K;
                case 3: return (value).K;
                case 4: return get().K;
                case 5: return value.TEXT;
                case 6: return value.s;
                case 7: return value.object;
                case 8: return value.array[0];
                case 9: return value.m();
                case 10: value.v(); return null;
                case 11: get().v(); return null;
                case 12: return value.s = 5;
                case 13: return value.s++;
                case 14: return value.s += 2;
                case 15: return value.TEXT + value.K;
                case 16: return value.object instanceof String;
                case 17: switch (value.K) { case 2: return 1; default: return 0; }
                case 18: return value.K > 1 ? value.K : 0;
                case 19: return new int[] { value.K };
                case 20: java.util.function.IntSupplier i = () -> value.K; return i.getAsInt();
                case 21: return values[0].K;
                case 22: return value.LIMIT;
                case 23: return get().count;
                default: return new Object() { int k() { return value.K; } }.k();
            }
        }
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    public static void main(String[] args) {
        User user = new User();
        Holder raw = user;
        raw.value = new Base();
        raw.values = new Base[] { new Base() };
        for (int form = 0; form <= 24; form++) {
            try {
                user.field(form);
                System.out.print("- ");
            } catch (ClassCastException e) {
                System.out.print(form + " ");
            }
        }
        raw.value = null;
        System.out.println(user.calls + " " + user.field(0) + " " + user.field(9));
    }
}
"#;

#[test]
fn values_are_cast_before_their_static_members_are_read() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("Main.java");
    fs::write(&source, SOURCE).unwrap();
    let run = |mut command: Command, name: &str| {
        let classes = work.path().join(name);
        let status = command
            .env("JAVA_HOME", &jdk.home)
            .args(["-nowarn", "-d"])
            .arg(&classes)
            .arg(&source)
            .status()
            .unwrap();
        assert!(status.success(), "{name}");
        let output = Command::new(jdk.java())
            .arg("-cp")
            .arg(&classes)
            .arg("Main")
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{name}: {errors}");
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    let forms: Vec<String> = (0..=24).map(|form| form.to_string()).collect();
    let expected = format!("{} 3 2 4", forms.join(" "));
    assert_eq!(run(Command::new(jdk.javac()), "javac"), expected);
    for options in [
        &["--mode=javac"][..],
        &["--mode=javac", "--release", "8"],
        &["--mode=ecj", "-21"],
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command.args(options);
        assert_eq!(run(command, &options.join("")), expected, "{options:?}");
    }
}
