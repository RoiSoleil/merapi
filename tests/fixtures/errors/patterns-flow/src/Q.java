public class Q {
    sealed interface S permits A, B, C {}
    record A(int x) implements S {}
    record B(String s) implements S {}
    final static class C implements S {}
    record R(S s, S t) {}
    sealed interface U permits V, W {}
    record V() implements U {}
    record W() implements U {}
    enum E { X, Y, Z }

    static int sealedMissing(S s) {
        return switch (s) {
            case A a -> 1;
            case B b -> 2;
        };
    }

    static int enumMissing(E e) {
        return switch (e) {
            case X -> 1;
        };
    }

    static int recordMissing(R r) {
        return switch (r) {
            case R(A a, S t) -> 1;
            case R(B b, A a) -> 2;
        };
    }

    static int nestedOk(R r) {
        return switch (r) {
            case R(A a, S t) -> 1;
            case R(B b, S t) -> 2;
            case R(C c, S t) -> 3;
        };
    }

    static void statement(Object o) {
        switch (o) {
            case String s -> System.out.println(s);
            case Integer i -> System.out.println(i);
        }
    }

    static int guard(Object o, int k) {
        k++;
        return switch (o) {
            case String s when s.length() > k -> 1;
            default -> 2;
        };
    }

    static int unionOk(U u) {
        return switch (u) {
            case V v -> 1;
            case W w -> 2;
        };
    }

    static String bindings(Object o) {
        if (!(o instanceof String s)) {
            return "no";
        }
        String t;
        if (o instanceof Integer i && i > 3) {
            t = "big";
        } else {
            t = "?";
        }
        return s + t;
    }
}
