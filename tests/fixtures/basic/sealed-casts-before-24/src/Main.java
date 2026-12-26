public class Main {
    sealed interface S permits CS, FS { }
    static non-sealed class CS implements S { }
    static final class FS implements S { }
    static class C { }
    sealed interface A permits N { }
    static non-sealed abstract class N implements A { }
    static abstract class M { }

    static Object cast(S s) {
        return (C) s;
    }

    static Object back(C c) {
        return (S) c;
    }

    static boolean same(S s, C c) {
        return s == c || c != s;
    }

    static boolean test(S s, C c) {
        return s instanceof C || c instanceof S || s instanceof C d && d == null;
    }

    static <T extends S> Object variable(T t) {
        return (C) t;
    }

    static Object abstracts(A a) {
        return (M) a;
    }

    static Object arrays(S[] s) {
        return (C[]) s;
    }

    public static void main(String[] args) {
        S s = new CS();
        System.out.println(test(s, new C()) + " " + same(s, new C()));
        System.out.println(cast(null) + " " + back(null) + " " + variable(null) + " " + abstracts(null) + " " + arrays(null));
        try {
            cast(s);
        } catch (ClassCastException e) {
            System.out.println("refused");
        }
    }
}
