class C<T extends C<T>> {
    private static class P {}
    static class Q {}
    private static int sx;
    private static void sm() {}
    T.P f1;
    T.Q f2;
    void g(T t) { int a = T.sx; T.sm(); Object o = T.P.class; }
}
