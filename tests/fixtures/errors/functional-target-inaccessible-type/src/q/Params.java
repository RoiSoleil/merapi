package q;

import p.A;

class Params {
    interface F<X> {
        void f(X x);
    }

    <T> void take(F<T> f, T t) {}

    void m() {
        take((x) -> {}, A.pk());
        take( x  -> {}, A.pk());
        take((x) -> System.out.println(), A.pk());
        take((x) -> System.out.println(x), A.pk());
        take((x) -> { Object o = x; }, A.pk());
        take((x) -> { x.hashCode(); }, A.pk());
    }
}
