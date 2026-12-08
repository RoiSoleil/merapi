import java.util.*;
import java.util.function.*;

class P {
    interface C {}

    static class G<T extends C> implements Iterable<T> {
        public Iterator<T> iterator() { return null; }
    }

    static <X> X call(Supplier<X> s) { return null; }
    static <X> X id(X x) { return x; }
    static void take(Object o) {}
    static void num(int i) {}
    static void num(String s) {}

    <W extends G<?>> void cond(W w, boolean b) {
        take(b ? id(w) : null);
        for (C c : w) {}
    }

    <W extends G<?>> void condLambda(W w, boolean b) {
        take(b ? (Supplier<Integer>) () -> { for (C c : w) {} return 1; } : null);
    }

    <W extends G<?>> void numeric(W w, boolean b) {
        num(b ? 1 : call(() -> { for (C c : w) {} return 2; }));
    }

    <W extends G<?>> void poly(W w) {
        take(id(call(() -> { for (C c : w) {} return 1; })));
    }

    <W extends G<?>> void explicitLambda(W w) {
        Runnable r = () -> { for (C c : w) {} };
    }

    <W extends G<?>> void switchExpr(W w, int i) {
        take(switch (i) { default -> { for (C c : w) {} yield 1; } });
    }

    <W extends G<?>> void condNumeric(W w, boolean b, Object o) {
        num(o instanceof String s ? 1 : call(() -> { for (C c : w) {} return 2; }));
    }

    <W extends G<?>> void numSwitch(W w, int i) {
        num(switch (i) { default -> { for (C c : w) {} yield 1; } });
    }

    <W extends G<?>> void numCond(W w, boolean b) {
        num(b ? 1 : switch (0) { default -> { for (C c : w) {} yield 1; } });
    }
}
