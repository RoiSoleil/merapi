import java.util.*;
import java.util.function.*;

class R {
    interface C {}

    static class G<T extends C> implements Iterable<T> {
        public Iterator<T> iterator() { return null; }
    }

    static <X> X call(Supplier<X> s) { return null; }

    <W extends G<?>> void twice(W w, W w2) {
        for (C c : w) {}
        for (C c : w2) {}
    }

    <W extends G<?>> void objectFirst(W w) {
        for (Object o : w) {}
        for (C c : w) {}
    }

    <V extends G<?>, W extends G<?>> void distinct(V v, W w) {
        for (C c : v) {}
        for (C c : w) {}
    }

    <W extends G<?>> void otherMethod(W w) {
        for (C c : w) {}
    }

    <W extends G<?>> void speculative(W w) {
        Object o = call(() -> { for (C c : w) {} return 1; });
    }
}
