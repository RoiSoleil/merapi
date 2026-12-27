import java.util.List;

class A {
    sealed interface S<T> {
    }

    static final class C<T> implements S<T> {
    }

    static final class D<T> implements S<List<T>> {
    }

    static final class E implements S<String> {
    }

    int local(boolean b, S<? super List<String>> x, S<? super List<String>> y) {
        var z = b ? x : y;
        return switch (z) {
            case C<?> c -> 1;
        };
    }

    int covered(boolean b, S<? super List<String>> x) {
        return switch (x) {
            case C<?> c -> 1;
            case D<?> d -> 2;
        };
    }
}
