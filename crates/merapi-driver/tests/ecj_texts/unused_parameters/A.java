interface I { void i(Object p); }

abstract class Base { void c(Object p) { p.hashCode(); } abstract void d(Object p); native void e(Object p); }

class A extends Base implements I {
    void m(Object used, Object unused, @SuppressWarnings("unused") Object quiet) { used.hashCode(); }

    @SuppressWarnings("unused") A(int i) { }

    A(long l) { }

    @SuppressWarnings("unused") void needless() { }

    public void i(Object p) { }

    void c(Object p) { }

    void d(Object p) { }

    /** @param p documented */
    void f(Object p, Object q) { }

    void g(int n, int k) { n++; Runnable r = () -> System.out.println(k); r.run(); }

    static void s(Object p) { }

    public static void main(String[] args) { }
}
