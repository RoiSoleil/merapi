public class Main {
    interface K { }
    sealed interface S permits A, T { }
    sealed interface T extends S permits A { }
    static final class A implements S, T { }
    static final class F { }
    sealed interface P permits N { }
    static non-sealed class N implements P { }

    static Object repeated(S s) {
        return (K) s;
    }

    static Object last(F f) {
        return (P) f;
    }
}
