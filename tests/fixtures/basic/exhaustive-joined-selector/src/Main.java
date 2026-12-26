public class Main {
    sealed interface S<T, U> {
    }

    static final class B implements S<String, String> {
    }

    static final class C<T> implements S<T, T> {
    }

    static int plain(S<String, ?> x) {
        return switch (x) {
            case B v -> 1;
        };
    }

    static int single(boolean b, S<String, ?> x) {
        return switch (b ? x : null) {
            case B v -> 2;
        };
    }

    static int joined(boolean b, S<?, ?> x, S<?, ?> y) {
        return switch (b ? x : y) {
            case B v -> 3;
            case C<?> v -> 4;
        };
    }

    public static void main(String[] args) {
        System.out.println(plain(new B()) + single(true, new B()));
        System.out.println(joined(true, new B(), null) + joined(false, null, new C<String>()));
    }
}
