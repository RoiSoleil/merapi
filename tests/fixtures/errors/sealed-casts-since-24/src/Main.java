public class Main {
    sealed interface S permits CS { }
    static non-sealed class CS implements S { }
    static class C { }

    static Object cast(S s) {
        return (C) s;
    }

    static boolean same(S s, C c) {
        return s == c;
    }

    static boolean test(S s) {
        return s instanceof C;
    }

    static boolean pattern(C c) {
        return c instanceof S s && s != null;
    }

    static int select(S s) {
        return switch (s) {
            case C c -> 1;
            default -> 2;
        };
    }
}
