class C1 {
    private void p() {}
    <T extends C1> void f(T t) { Runnable r = t::p; }
    void g(java.util.List<? extends C1> l) { Runnable r = l.get(0)::p; }
    <T extends C1> void h(T t) { t.p(); }
}
