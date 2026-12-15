class O {
    static class I { private int x; private void m() {} private static int s; private class J {} }
    <T extends I> void f(T t) { int y = t.x; t.m(); int z = t.s; }
    private int ox;
    static class N { <U extends O> void g(U u) { int q = u.ox; } }
    <V extends I & Runnable> void h(V v) { v.m(); }
}
