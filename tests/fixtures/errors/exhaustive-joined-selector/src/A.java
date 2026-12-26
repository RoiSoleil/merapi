public class A {
    sealed interface S<T, U> {
    }

    static final class B implements S<String, String> {
    }

    static final class C<T> implements S<T, T> {
    }

    static int conditional(boolean b, S<String, ?> x, S<String, ?> y) {
        return switch (b ? x : y) {
            case B v -> 1;
        };
    }

    static int selected(int i, S<String, ?> x, S<String, ?> y) {
        return switch (switch (i) {
            case 0 -> x;
            default -> y;
        }) {
            case B v -> 1;
        };
    }

    static int nested(boolean b, S<String, ?> x, S<String, ?> y) {
        return switch ((b ? x : (b ? y : null))) {
            case B v -> 1;
        };
    }

    static int element(S<String, ?>[] x) {
        return switch (x[0]) {
            case B v -> 1;
        };
    }

    static int concrete(boolean b, S<String, String> x, S<String, Integer> y) {
        return switch (b ? x : y) {
            case B v -> 1;
        };
    }
}
