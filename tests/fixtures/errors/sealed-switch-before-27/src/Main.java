public class Main {
    interface A { }
    sealed interface S permits F { }
    static final class F implements S, A { }

    static int select(S v) {
        return switch (v) {
            case A a -> 0;
        };
    }
}
