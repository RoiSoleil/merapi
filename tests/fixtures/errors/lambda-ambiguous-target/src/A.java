class AmbiguousCallTarget {
    interface Sam0 {
        void m();
    }

    interface Sam1<X> {
        void m(X x);
    }

    interface Sam2<X, Y> {
        void m(X x, Y y);
    }

    void m0() {
    }

    void m1(String s) {
    }

    void m2(String s1, String s2) {
    }

    void m01() {
    }

    void m01(String s) {
    }

    void m012() {
    }

    void m012(String s) {
    }

    void m012(String s1, String s2) {
    }

    static String g(Sam0 s) {
        return null;
    }

    static <U> U g(Sam1<U> s) {
        return null;
    }

    static <U> U g(Sam2<U, String> s) {
        return null;
    }

    void test() {
        String s4 = g(this::m01);
        String s5 = g(this::m012);
    }
}
