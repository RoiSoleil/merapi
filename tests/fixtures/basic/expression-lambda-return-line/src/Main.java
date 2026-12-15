import java.util.function.Consumer;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
    int v = 4;

    Runnable anon() { return () -> new Object() {
        int f() { return 2; }
    }.f(); }

    Runnable print() { return () -> System.out
        .println(v); }

    Supplier<Object> value() { return () -> new Object()
        .getClass(); }

    Function<String, Void> toVoid() { return s -> null; }

    Consumer<String> length() { return s -> s
        .length(); }

    public static void main(String[] args) {
        Main m = new Main();
        m.anon().run();
        m.print().run();
        System.out.println(m.value().get() + " " + m.toVoid().apply("x"));
        m.length().accept("abc");
    }
}
