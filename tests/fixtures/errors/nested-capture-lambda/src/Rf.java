import java.util.function.*;

public class Rf {
    void n(int a, int b) {
        a = 1;
        b = 2;
        Object f = new Object() {
            Runnable r = () -> System.out.println(a);
        };
        Runnable g = () -> {
            class L { int v() { return b; } }
            new L();
        };
        Supplier<Object> h = () -> new Object() { int w() { return a; } };
    }
}
