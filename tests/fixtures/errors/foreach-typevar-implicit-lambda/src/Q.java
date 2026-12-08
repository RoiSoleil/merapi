import java.util.*;
import java.util.function.*;
class Q {
    interface C {}
    static class G<T extends C> implements Iterable<T> { public Iterator<T> iterator() { return null; } }
    static <X> X call(Supplier<X> s) { return null; }
    static <X> X id(X x) { return x; }
    static void take(Object o) {}
    static void run(Runnable r) {}
    static void run2(Consumer<String> r) {}
    static void run3(Consumer<String> r) {}
    <X> X call2(Supplier<X> s) { return null; }
    static <X> X fn(Function<String, X> f) { return null; }
    static void ov(Consumer<String> c) {}
    static void ov(Function<String, Integer> c) {}
    static void ov2(Consumer<String> c) {}
    static void ov2(Runnable c) {}
    static int run4(Consumer<String> r) { return 0; }
    static void num(int i) {}
    static void num(String s) {}
    <W extends G<?>> void c1(W w, boolean b) { run2(x -> { for (C c : w) {} }); }
    <W extends G<?>> void c2(W w, boolean b) { fn(x -> { for (C c : w) {} return 1; }); }
    <W extends G<?>> void c3(W w, boolean b) { take(fn(x -> { for (C c : w) {} return 1; })); }
    <W extends G<?>> void c4(W w, boolean b) { ov(x -> { for (C c : w) {} }); }
    <W extends G<?>> void c5(W w, boolean b) { Consumer<String> k = x -> { for (C c : w) {} }; }
    <W extends G<?>> void c6(W w, boolean b) { take((Consumer<String>) x -> { for (C c : w) {} }); }
    <W extends G<?>> void c7(W w, boolean b) { run2(x -> { for (C c : w) {} }); for (C c : w) {} }
    <W extends G<?>> void c8(W w, boolean b) { take(call(() -> run4(x -> { for (C c : w) {} }))); }
    <W extends G<?>> void c9(W w, boolean b) { Function<String, Integer> f = b ? x -> { for (C c : w) {} return 1; } : null; }
    <W extends G<?>> void c10(W w, boolean b) { run2(b ? x -> { for (C c : w) {} } : null); }
    <W extends G<?>> void c11(W w, boolean b) { fn((String x) -> { for (C c : w) {} return 1; }); }
    <W extends G<?>> void c12(W w, boolean b) { ov2(x -> { for (C c : w) {} }); }
}
