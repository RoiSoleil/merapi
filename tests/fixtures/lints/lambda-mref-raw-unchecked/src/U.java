import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

class U {
    static <T> List<T> wrap(List<T> l) {
        return l;
    }

    static <T extends Exception> List<T> risky(List<T> l) throws T {
        return l;
    }

    static <R> R get(Supplier<R> s) {
        return s.get();
    }

    static <A, R> R apply(Function<A, R> f, A a) {
        return f.apply(a);
    }

    void m(List raw) {
        List<String> a = apply(U::wrap, raw);
        Function<List, List<String>> f = U::wrap;
        List<String> b = get(() -> apply(U::wrap, raw));
        Object c = get(() -> apply(U::wrap, raw));
        List<Integer> d = get(() -> {
            List<Integer> l = apply(U::wrap, raw);
            return apply(U::wrap, l);
        });
    }
}
