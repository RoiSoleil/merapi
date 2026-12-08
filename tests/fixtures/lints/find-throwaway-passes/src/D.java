import java.util.*;
import java.util.function.*;

class D {
    static <X> X id(X x) { return x; }
    static <X> X call(Supplier<X> s) { return null; }
    static void take(Object o) {}
    static void num(int i) {}
    static void num(String s) {}
    interface I { int m(); }

    void a(boolean b) {
        take(b ? new Object() { void m() { List<String> l = new ArrayList<String>(); } } : null);
    }

    void c(boolean b) {
        take(id(new Object() { void m() { List<String> l = new ArrayList<String>(); } }));
    }

    void d(boolean b) {
        num(b ? 1 : new I() { public int m() { List<String> l = new ArrayList<String>(); return 1; } }.m());
    }

    void e() {
        take(id(call(() -> new Object() { void m() { List<String> l = new ArrayList<String>(); } })));
    }

    void f(boolean b) {
        take(b ? id(new Object() { void m() { class L { List<String> l = new ArrayList<String>(); } } }) : null);
    }

    void g() {
        Supplier<Object> s = id(() -> new Object() { void m() { List<String> l = new ArrayList<String>(); } });
    }

    void h() {
        take(id(Optional.of(new Object() { void m() { List<String> l = new ArrayList<String>(); } })));
    }
}
