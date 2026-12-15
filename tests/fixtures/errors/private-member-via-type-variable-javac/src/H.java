class H {
    static class I { private void m() {} public void m(int a) {} private void p(String s) {} public void p(Object o) {} }
    <W extends I> void h(W w) { w.m(); w.p(""); w.m(1); }
}
