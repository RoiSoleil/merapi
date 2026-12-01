import java.util.List;
import java.util.Set;
import java.util.function.Function;
import java.util.function.Supplier;

class T {
    static <R> R get(Supplier<R> s) {
        return s.get();
    }

    static <A, R> R apply(Function<A, R> f, A a) {
        return f.apply(a);
    }

    static <X> X id(X x) {
        return x;
    }

    static <X> List<X> listOf(X x) {
        return List.of(x);
    }

    void m() {
        Set<String> a = get(() -> id(listOf("a")));
        int b = get(() -> id(listOf(1)));
        List<String> c = apply(x -> {
            List<Integer> l = id(listOf(x));
            return id(l);
        }, 1);
        Set<Integer> d = apply(x -> id(listOf(x)), 2);
    }
}
