import java.util.ArrayList;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
    static <T> T id(T t) {
        return t;
    }

    static <A, B extends A> B same(Supplier<? extends A> a, B b, B c) {
        return c;
    }

    static <A, B extends A, C extends B, D extends B> B mixed(Supplier<? extends A> a, B b, C c, Consumer<? super D> d) {
        return b;
    }

    static <T> T get(Supplier<? extends T> s) {
        return s.get();
    }

    static <A, B> B apply(A a, Function<A, B> f, Supplier<? extends B> d) {
        return f.apply(a);
    }

    static <T> T last(T a, T b) {
        return b;
    }

    static <T> Consumer<T> consumer() {
        return t -> { };
    }

    public static void main(String[] args) {
        Object first = id(same(() -> new Object(), 1, "b"));
        Object second = id(mixed(() -> new ArrayList<String>(), 1, new StringBuilder(), Main.<Object>consumer()));
        Object third = id(same(() -> id(same(() -> new Object(), 1, "c")), 2L, "d"));
        Number number = 1.5;
        Object fourth = last(number, get(() -> apply("e", v -> number, () -> 3)));
        Object fifth = last("f", get(() -> { return apply("g", v -> v + "h", () -> "i"); }));
        CharSequence sixth = last("j", number == null ? null : apply(4, v -> "k" + v, () -> "l"));
        System.out.println(fourth + " " + fifth + " " + sixth);
        System.out.println(first + " " + second + " " + third);
    }
}
