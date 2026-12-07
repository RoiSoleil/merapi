class VE {
    static class Id {}
    static value class A extends Id {}
    static sealed value class B permits C {}
    static final value class C extends B {}
    static value class D {
        protected void finalize() {}
        synchronized void m() {}
    }
    static value class F {
        int x;
        void set() { x = 1; }
    }
    value interface G {}
    value enum H { X }
    static value class J {
        final int y;
        J() { super(); y = 1; }
    }
    void s(F f) { synchronized (f) {} }
}
