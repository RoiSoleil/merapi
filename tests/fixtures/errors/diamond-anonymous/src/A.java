import java.util.List;
import java.util.function.Supplier;
public class A {
    static abstract class Adapter<T> { abstract T read(); }
    static class Box<T> { Box(T t) { } }
    static <T> List<? extends T> wild(T t) { return null; }
    void m(List<?> l) {
        Adapter<String> a = new Adapter<>() { String read() { return "x"; } public void extra() { } private void ok() { } };
        Supplier<String> s = new Supplier<>(1) { public String get() { return "y"; } };
        Object o = new Box<>(l) { };
        Object p = new Box<>(1 == 1 ? 1 : "s") { };
        Object q = new String<>() { };
    }
}
