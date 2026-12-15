class L<T extends L<T>> {
    private static int sm() { return 0; }
    private int m() { return 0; }
    private int f;
    void g(T t) { String a = T.sm(); String b = t.m(); String c = t.f; }
}
