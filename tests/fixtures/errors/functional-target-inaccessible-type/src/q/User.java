package q;

import java.util.List;
import p.A;

class User {
    interface F<X> {
        void f(X x);
    }

    <T> void take(F<T> f, T t) {}

    <T> void takeList(F<? extends T> f, List<T> t) {}

    void m() {
        take(x -> {}, A.h());
        take((x) -> System.out.println(x), A.pk());
        take(System.out::println, A.h());
        take(Object::hashCode, A.pk());
        takeList(x -> {}, A.hs());
        take(x -> {}, "ok");
        take(String::length, "ok");
    }
}
