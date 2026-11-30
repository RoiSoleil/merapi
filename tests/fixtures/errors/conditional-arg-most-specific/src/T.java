import java.util.concurrent.Callable;
import java.util.function.Supplier;

class T {
    interface Both extends Supplier<String>, Callable<String> {}

    static String m(Supplier<String> s) {
        return "supplier";
    }

    static String m(Callable<String> c) {
        return "callable";
    }

    void a(boolean b, Both x, Both y, Supplier<String> s) {
        m(b ? s : s);
        m(b ? () -> "x" : () -> "y");
        m(b ? x : y);
    }
}
