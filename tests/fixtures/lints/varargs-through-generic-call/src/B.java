import java.util.Arrays;
import java.util.List;
import java.util.Objects;
import java.util.stream.Stream;

class B<T> {
    B(Stream<? extends List<? super T>> s) {
    }

    @SafeVarargs
    B(List<? super T>... c) {
        this(Arrays.stream(check(c)));
    }

    static <X> X check(X x) {
        return x;
    }

    static <X> X named(X x, String s) {
        return x;
    }

    @SafeVarargs
    static <T> Stream<T> stream(T... t) {
        return Arrays.stream(check(t));
    }

    @SafeVarargs
    static <T> List<T> nested(T... t) {
        return Arrays.asList(check(named(t, "")));
    }

    @SafeVarargs
    static <T> void all(T... t) {
        Object o = check(t);
        Object[] p = check(t);
        T[] q = check(t);
        take(check(t));
        T[] r = Objects.requireNonNull(t);
        check(t);
    }

    static void take(Object[] o) {
    }
}
