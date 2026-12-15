import java.util.List;
class M {
    static class I { private int x; private void m() {} }
    void g(List<? extends I> l) { int a = l.get(0).x; }
    <V extends I & Runnable> void h(V v) { V.nf = 1; }
}
class Other {
    void g(List<? extends M.I> l) { l.get(0).m(); }
}
