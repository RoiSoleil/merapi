package p;

import java.util.*;
import java.util.function.*;

class C {
    static void m(C c, List<String> l) {}
    static void m(C c, List<Integer> l) {}
    void m(List<Integer> l) {}

    void f() {
        BiConsumer<C, List<Integer>> f = C::m;
    }
}

class D {
    static void m(D d, List<Integer> l) {}
    void m(List<String> l) {}
    void m(List<Integer> l) {}

    void f() {
        BiConsumer<D, List<Integer>> f = D::m;
    }
}

class E {
    static void m(E e, List<Integer> l) {}
    void m(List<Integer> l) {}

    void f() {
        BiConsumer<E, List<Integer>> f = E::m;
    }
}
