import java.util.List;
import java.util.function.Function;

public class Main {
    interface Visitor<V> { V visit(); }
    static class DefaultVisitor<V> implements Visitor<V> {
        public V visit() { return null; }
    }
    interface Box<T> { }
    static <T> T accept(Visitor<T> visitor) { return visitor.visit(); }
    static <R> R map(Function<String, ? extends R> f) { return f.apply(""); }

    static Object anon() {
        return map(e -> accept(new DefaultVisitor<Box<?>>() { }));
    }

    static Object plain() {
        return map(e -> accept(new DefaultVisitor<Box<?>>()));
    }

    static Object direct() {
        Box<?> b = accept(new DefaultVisitor<Box<?>>() { });
        return b;
    }

    public static void main(String[] args) {
        System.out.println(anon() == null && plain() == null && direct() == null);
    }
}
