import java.util.*;

class V<X> {
    V() { }
    V(List<X> l) { }
    <E extends Exception> V(Iterable<E> a, int k) throws E { }
    void vs(List<X>... ls) { }
    static <T> void tv(T t, List<T>... ls) { }

    static class Foo<Y extends Exception> {
        Foo() throws Y { }
        <Z extends Exception> Foo(Z z) throws Y, Z { }
    }

    void m(List rl, V<String> vs) throws Exception {
        new V<String>(rl);
        new V<String>(rl, 1);
        vs.vs(rl, rl);
        tv("a", rl);
        new V<>(rl);
        Foo<RuntimeException> f = new Foo<>();
        new Foo<RuntimeException>(new RuntimeException());
    }

    void n() {
        new Foo<>(new RuntimeException());
    }
}
