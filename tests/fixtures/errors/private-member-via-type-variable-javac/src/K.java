import java.util.List;
class K {
    interface J { static void sm() {} }
    static class I { private void m() {} }
    <W extends J> void f(W w) { w.sm(); }
    void g(List<? extends I> l) { l.get(0).m(); }
    <X extends List<? extends I>> void q(X x) { x.get(0).m(); }
}
