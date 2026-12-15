class A {
    private int x;
    private void m() {}
    private static int s;
    <T extends A> void f(T t) { int y = t.x; t.m(); int z = t.s; }
    static class N { <U extends A> void g(U u) { u.m(); } }
}
