class B<T extends B<T>> {
    private int x;
    private void m() {}
    void f(T t) { int y = t.x; t.m(); }
}
