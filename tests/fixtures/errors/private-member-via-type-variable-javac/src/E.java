class E {
    static class I { }
    <V extends I & Runnable> void h(V v) { v.nope(); V.snope(); }
}
