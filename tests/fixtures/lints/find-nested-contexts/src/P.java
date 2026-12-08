import java.util.*;
import java.util.function.*;

class P {
    static <T> T id(T t) { return t; }
    static void run(Runnable r) {}
    static <R> R call(Supplier<R> s) { return null; }

    interface C {}

    static class G<T extends C> implements Iterable<T> {
        public Iterator<T> iterator() { return null; }
    }

    abstract class Inner<A> {
        final String label;
        Inner(String s) { label = s; }
        abstract String c(A a);
    }

    static class Base<X> {
        <Y> Base(Y y) {}
    }

    static class Sub extends Base<String> {
        Sub() {
            <Integer>super(1);
        }
        Sub(String s) {
            this();
        }
    }

    int m(int k) {
        run(() -> { int a = k; });
        call(() -> { int b = k; return b; });
        int r = id(switch (k) { case 1 -> { int c = k; yield c; } default -> List.<String>of().size(); });
        int s = switch (k) { case 1 -> { int d = k; yield d; } default -> List.<String>of().size(); };
        Function<Integer, Integer> f = x -> switch (x) { case 1 -> List.<String>of().size(); default -> 0; };
        call(() -> switch (k) { case 1 -> List.<String>of().size(); default -> 0; });
        run(() -> List.<String>of());
        switch (k) {
            case 1 -> List.<String>of();
            default -> { }
        }
        return id(switch (k) { default -> { int e = k; yield e; } });
    }

    <X extends G<C>, Y extends List<String>, Z extends List<? extends C>, W extends G<?>, V extends G<?>> void loops(X x, Y y, Z z, W w, V v, G<?> g) {
        for (C c : x) {}
        for (String t : y) {}
        for (C c : z) {}
        for (Object o : w) {}
        for (C c : v) {}
        for (C c : g) {}
    }

    class Outer extends P {
        void inner(List<Inner<Integer>> l) {
            Inner<Integer> a = new Inner<Integer>("x") { String c(Integer i) { return label; } };
            l.add(new Inner<Integer>("y") { String c(Integer i) { return ""; } });
        }
    }
}
