import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

class Test {
    static native <A> A two(A a, A b);

    static native <A> A sup(Supplier<? extends A> a);

    static native <A, B extends A> A same(Supplier<? extends A> a, B b, B c);

    static native <A, B> B h(A a, Function<A, B> f, Supplier<? extends B> d);

    static void test(int n, List<String> list, Number number, CharSequence chars) {
        Object expression = two("s", sup(() -> h(1, v -> "s", () -> 2)));
        Object block = two("s", sup(() -> { return h(1, v -> "s", () -> 2); }));
        Object conditional = two((n > 1 ? h(n, v -> number, () -> 1) : list), "s");
        Object switched = two("s", sup(() -> switch (n) { case 0 -> h(n, v -> number, () -> 1); default -> 2; }));
        Object nested = two("s", sup(() -> sup(() -> h(1, v -> "s", () -> 2))));
        Object bounded = same(() -> h(n, v -> chars, () -> new StringBuilder("b")), sup(() -> "s"), "s");
    }
}
