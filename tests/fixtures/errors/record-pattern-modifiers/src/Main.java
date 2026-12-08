import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

public class Main {
    record Box(Object value) {}

    record Pair<T>(T first, T second) {}

    @Target(ElementType.TYPE_USE)
    @interface Use {}

    @interface Decl {}

    void test(Object o, Pair<String> p) {
        boolean a = o instanceof @Decl Box(var v);
        boolean b = o instanceof @Use Box(var v);
        boolean c = p instanceof Pair<@Use String>(var f, var s);
        switch (o) {
            case final Box(Object v) -> {}
            case Pair<?>(final Box(var v), var s) -> {}
            default -> {}
        }
    }
}
