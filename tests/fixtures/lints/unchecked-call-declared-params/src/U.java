import java.util.*;

class U<X> {
    void take(List<X> l) { }
    static <E extends Exception> void gen(Iterable<E> a, E e) throws E { }
    static <T> void two(List<T> a, T t) { }

    void m(List<String> s, Collection raw, List rl, U<String> us) {
        s.addAll(raw);
        us.take(rl);
        two(rl, "a");
        U.<RuntimeException>gen(rl, null);
        new U<String>().take(rl);
    }
}
