class T {
    static class Params<E> {}

    interface Customizer<E> {
        Params<E> customize(Params<E> p);
    }

    static <X> X id(X x) {
        return x;
    }

    static <X> X any(Class<X> type) {
        return null;
    }

    void m(Customizer<?> c) {
        Params<String> p = id(c.customize(any(Params.class)));
        String s = id(c.customize(any(Params.class)));
    }
}
