public class Main {
    sealed interface K<T extends Comparable<T>> {
    }

    record R<T extends Comparable<T>>(T c) implements K<T> {
    }

    sealed interface A<T extends Comparable<T>> extends AutoCloseable {
        @Override
        default void close() {
            System.out.println("close");
        }
    }

    record Q<T extends Comparable<T>>(T c) implements A<T> {
    }

    static class B<T> {
        T f;

        B(T f) {
            this.f = f;
        }
    }

    static class D<T extends Number> extends B<T> {
        D(T f) {
            super(f);
        }
    }

    static boolean variable(K<? super Integer> o) {
        var v = o;
        return v instanceof R(var w) && w != null;
    }

    static int selector(K<? super Integer> o) {
        var v = o;
        return switch (v) {
            case R(var w) -> 1;
        };
    }

    static boolean resource(A<? super Integer> o) {
        try (var v = o) {
            return v instanceof Q(var w) && w != null;
        }
    }

    static Number joined(D<Number> x, D<Integer> y, boolean b) {
        var v = b ? x : y;
        return v.f;
    }

    static Number elements(B<? extends Number>[] x, D<?>[] y, boolean b) {
        return (b ? x[0] : y[0]).f;
    }

    public static void main(String[] args) {
        R<Integer> r = new R<>(1);
        System.out.println(variable(r) + " " + selector(r));
        System.out.println(joined(new D<>(2.5), new D<>(1), false));
        System.out.println(resource(new Q<>(1)));
        B<?>[] x = {new B<>(1)};
        D<?>[] y = {new D<>(2.5)};
        @SuppressWarnings("unchecked")
        B<? extends Number>[] numbers = (B<? extends Number>[]) x;
        System.out.println(elements(numbers, y, true) + " " + elements(numbers, y, false));
    }
}
