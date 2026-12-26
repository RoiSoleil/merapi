import java.util.*;

class Nested {
    static class P<T> {
        static <X> P<X> of(List<X> list) {
            return null;
        }
    }

    static <E> List<E> one(E e) {
        return null;
    }

    static <T> List<T> copy(Collection<? extends T> c) {
        return null;
    }

    static <T> T id(T t) {
        return t;
    }

    void source(P raw) {
        P<P<String>> p = P.of(new ArrayList<>(one(raw)));
    }

    void standalone(List<P> raws) {
        P<P<String>> p = P.of(copy(new LinkedList<>(raws)));
    }

    void shared(List raw) {
        List<List<List<String>>> l = id(new ArrayList<>(Arrays.asList(raw, Collections.emptyList())));
    }
}
