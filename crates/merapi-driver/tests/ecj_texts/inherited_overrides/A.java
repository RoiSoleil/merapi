class V<T> {
    void d(T t) {}
}

class M extends V<Class<?>> {
    void d(Class r) {}
    void g(Class r, Class<?> q) {
        d(r);
        d(q);
    }
}

interface W<T> {
    default <Q> void w(T t) {}
}

class N implements W<Class<?>> {
    public <Z> void w(Class t) {}
    void g(Class r, N n) {
        n.w(r);
    }
}
