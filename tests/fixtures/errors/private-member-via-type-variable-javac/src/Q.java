import java.util.function.Consumer;
class Q {
    static class I { private void m() {} private void p(String s) {} public void p(Object o) {} }
    interface R { }
    <V extends I & R> void h(V v) { Runnable r = v::m; }
    <W extends I> void k(W w) { Consumer<String> c = w::p; Consumer<W> d = W::m; }
}
class Q2 {
    static class I { }
    interface R { }
    <V extends I & R> void h(V v) { Runnable r = v::nope; }
    <W extends I> void k(W w) { Runnable r = w::nope; }
}
