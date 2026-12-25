package q;

import java.util.List;
import java.util.Objects;

public class Arguments extends p.G<Integer> {
    Arguments() { t = 1; }
    static <X> X id(X x) { return x; }
    static void object(Object x) { }
    static void many(Object... x) { }
    class N {
        void add(List<Integer> l) { l.add(++t); l.add(t += 2); }
        void generic() { id(++t); Objects.requireNonNull(t -= 1); }
        void objects() { object(++t); many(++t, t *= 2); }
        void lock() { synchronized (++t) { object(t); } }
        int hash() { return (++t).hashCode(); }
        Integer cast() { return (Integer) (--t); }
        Object value() { return t += 3; }
        String text() { return "" + ++t; }
    }
}
