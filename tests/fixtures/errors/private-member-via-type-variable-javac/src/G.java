class G {
    static class I { private void m() {} private static void sm() {} public void m(int a) {} }
    interface R { }
    <V extends I & R> void h(V v) { V.snope(); V.sm(); v.m(); ((I & R) v).m(); }
    <T extends V, V extends I & R> void k(T t) { t.m(); T.sm(); }
}
