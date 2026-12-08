class T {
    interface F { default Object clone() { return null; } void m(); }
    interface G { default void finalize() { } void m(); }
    interface P { default Object clone() { return null; } }
    interface H extends P { void m(); }
    interface K { void m(); }
    interface L { default int clone(int x) { return x; } void m(); }
    F f1 = () -> {};
    G g1 = () -> {};
    H h1 = () -> {};
    Object o = (K & P) () -> {};
    L l1 = () -> {};
    G g2 = this::n;
    void n() { }
}
