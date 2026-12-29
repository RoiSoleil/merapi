use std::fs;
use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

const SOURCE: &str = r#"
import java.io.*;
import java.nio.file.Path;
import java.util.*;
import java.util.function.*;

public class Main {
    interface F<A, B> extends Function<A, B>, Serializable { }
    interface S<A> extends Supplier<A>, Serializable { }
    interface Plain { }
    interface Named { String toString(); boolean equals(Object other); }
    interface Inherited extends Named { }
    interface Other { String toString(); }
    interface Both extends Other, Named { }

    static class Printed implements Plain, Inherited, Both {
        public String toString() { return "printed"; }
    }

    static void check(String name, Object lambda, Object value) throws Exception {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        new ObjectOutputStream(bytes).writeObject(lambda);
        var replace = lambda.getClass().getDeclaredMethod("writeReplace");
        replace.setAccessible(true);
        var form = (java.lang.invoke.SerializedLambda) replace.invoke(lambda);
        String recorded = form.getImplMethodKind() + " " + form.getImplClass();
        try {
            var in = new ByteArrayInputStream(bytes.toByteArray());
            Object copy = new ObjectInputStream(in).readObject();
            Object result = copy instanceof Function
                ? ((Function<Object, Object>) copy).apply(value)
                : ((Supplier<Object>) copy).get();
            System.out.println(name + " " + recorded + " " + result);
        } catch (InvalidObjectException | ClassCastException e) {
            System.out.println(name + " " + recorded + " " + e.getClass().getName());
        }
    }

    public static void main(String[] args) throws Exception {
        check("list", (F<List<String>, Integer>) List::hashCode, List.of("a"));
        check("path", (F<Path, String>) Path::toString, Path.of("p"));
        check("sequence", (F<CharSequence, String>) CharSequence::toString, "s");
        check("collection", (F<Collection<String>, Integer>) Collection::hashCode, List.of("a"));
        check("plain", (F<Plain, String>) Plain::toString, new Printed());
        check("named", (F<Named, String>) Named::toString, new Printed());
        check("inherited", (F<Inherited, String>) Inherited::toString, new Printed());
        check("both", (F<Both, String>) Both::toString, new Printed());
        check("class", (F<Object, String>) Object::toString, "o");
        check("size", (F<List<String>, Integer>) List::size, List.of("a"));
        List<String> list = new ArrayList<>(List.of("b"));
        check("bound", (S<String>) list::toString, null);
        CharSequence text = "c";
        check("text", (S<Integer>) text::hashCode, null);
    }
}
"#;

const ECJ: &str = "\
list 5 java/lang/Object java.io.InvalidObjectException
path 5 java/lang/Object java.io.InvalidObjectException
sequence 5 java/lang/Object java.io.InvalidObjectException
collection 5 java/lang/Object java.io.InvalidObjectException
plain 5 java/lang/Object printed
named 5 java/lang/Object java.io.InvalidObjectException
inherited 5 java/lang/Object java.io.InvalidObjectException
both 5 java/lang/Object java.io.InvalidObjectException
class 5 java/lang/Object o
size 9 java/util/List 1
bound 5 java/lang/Object [b]
text 5 java/lang/Object 99
";

fn run(java: &Path, classes: &Path) -> String {
    let output = Command::new(java)
        .arg("-cp")
        .arg(classes)
        .arg("Main")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    String::from_utf8(output.stdout)
        .unwrap()
        .replace("\r\n", "\n")
}

#[test]
fn serialized_references_to_object_methods_are_read_back_like_the_compiler_of_the_mode() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let source = work.path().join("Main.java");
    fs::write(&source, SOURCE).unwrap();
    let expected_classes = work.path().join("javac");
    let status = Command::new(jdk.javac())
        .args(["-nowarn", "-d"])
        .arg(&expected_classes)
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success());
    let expected = run(&jdk.java(), &expected_classes);
    assert!(expected.contains("size 9 java/util/List 1"), "{expected}");
    for (mode, expected) in [("--mode=javac", expected.as_str()), ("--mode=ecj", ECJ)] {
        let classes = work.path().join(mode);
        let mut command = Command::new(env!("CARGO_BIN_EXE_merapi"));
        command.arg(mode).env("JAVA_HOME", &jdk.home);
        if mode == "--mode=ecj" {
            command.arg("-21");
        }
        let status = command
            .args(["-nowarn", "-d"])
            .arg(&classes)
            .arg(&source)
            .status()
            .unwrap();
        assert!(status.success(), "{mode}");
        assert_eq!(run(&jdk.java(), &classes), expected, "{mode}");
    }
}
