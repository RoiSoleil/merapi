import java.util.*;
import java.util.function.*;

class F {
    static <X> X call(Supplier<X> s) { return null; }
    static void num(int i) {}
    static void num(String s) {}

    void m(boolean b) {
        num(b ? 1 : call(() -> { List<String> l = new ArrayList<String>(); return l.size(); }));
        int x = b ? 1 : call(() -> { List<String> l = new ArrayList<String>(); return l.size(); });
        num(b ? 1 : switch (x) { default -> { List<String> l = new ArrayList<String>(); yield l.size(); } });
    }
}
