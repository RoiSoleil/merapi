import java.util.function.Supplier;

class Main {
    class V {}

    static void f() {
        Supplier<V> s = V::new;
    }

    Main(Supplier<V> s) {}

    Main() {
        this(V::new);
    }

    void ok() {
        Supplier<V> s = V::new;
    }
}
