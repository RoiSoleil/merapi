class F {
    static class I { }
    <W extends I> void h(W w) { W.snope(); int a = W.nf; }
    <V extends I & Runnable> void g(V v) { int a = V.nf; int b = v.nf; }
}
