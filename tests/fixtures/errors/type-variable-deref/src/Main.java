import java.util.List;

public class Main<T> {
    Class<?> a = T.class;
    Class<?> b = T[][].class;

    @interface X {
        Class<?> value();
    }

    @X(T.class)
    static class D<Y> {}

    static class C {}

    class E<U extends Main<?>> extends D<U.C> {}

    class F<U extends Main<?>> {
        U.C ok;
    }

    <V extends List<String>> void m(V v) {
        Object o = V.class;
    }
}
