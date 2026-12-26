class A<T> {
    @Deprecated
    T field;

    @Deprecated
    A() {
    }

    A(int i) {
        this();
    }

    @Deprecated
    T method() {
        return field;
    }

    T implicit() {
        return method();
    }

    T explicit(A<T> a, A<String> b) {
        b.method();
        return this.field == a.field ? this.method() : a.method();
    }

    @SuppressWarnings("deprecation")
    T needed() {
        return method();
    }

    A<String> created() {
        return new A<String>();
    }
}

class B {
    @Deprecated
    static void old() {
    }

    void m(G<String> g) {
        old();
        g.old();
    }

    static class G<T> {
        @Deprecated
        void old() {
        }
    }
}
