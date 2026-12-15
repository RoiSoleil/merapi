class D {
    static class I { private int x; private void m() {} private static class P {} private static void sm() {} static class Q {} }
    <V extends I & Runnable> void h(V v) { v.m(); int a = v.x; V.sm(); V.P p = null; V.Q q = null; }
    <W extends I> void k(W w) { W.P p = null; Object o = new W.P(); Object c = W.P.class; }
    class In<X extends D> { private int y; void z(X x) { int b = x.ox; } }
    private int ox;
}
