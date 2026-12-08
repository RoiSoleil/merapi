class U {
    interface P { default Object clone() { return null; } }
    interface K { void m(); }
    void f(Object x) {
        Object o = (K & P) x;
        Object p = (Runnable & P) x;
    }
    <T extends K & P> void g(T t) { }
    <S extends P> void h(S s) { }
    Object q = (P) null;
}
