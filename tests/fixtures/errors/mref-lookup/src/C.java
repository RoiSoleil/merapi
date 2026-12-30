class MrefLookup4a {
    interface F<X> { void m(X x); }
    interface G<X> { Integer m(X x); }
    void m1(Integer i) {}
    void m2(Integer i) {}
    void m2(String i) {}
    <Z> void g(F<Z> fz) {}
    <Z> void g(G<Z> gz) {}
    void test() { g(this::m1); g(this::m2); }
}
class MrefLookup4b {
    interface F<X> { void m(X x); }
    interface G<X> { Integer m(X x); }
    void m1(Integer i) {}
    void m2(Integer... i) {}
    <Z> void g(F<Z> f) {}
    <Z> void g(G<Z> g) {}
    void test() { g(this::m1); g(this::m2); }
}
class MrefLookup5 {
    interface SAM { void m(MrefLookup5 rec, String x); }
    void m1(MrefLookup5 rec, String x) {}
    static void m1(MrefLookup5 rec, Object x) {}
    void m1(String x) {}
    static void m2(MrefLookup5 rec, String x) {}
    void m2(Object x) {}
    static void m2(String x) {}
    static void test() {
        SAM a = MrefLookup5::m1;
        SAM b = MrefLookup5::m2;
    }
}
