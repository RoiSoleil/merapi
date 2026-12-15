class P {
    interface J { static void sm() {} }
    <W extends J> void f(W w) { W.sm(); w.sm(); }
}
class P2 {
    interface R { static void sr() {} }
    static class I { }
    <V extends I & R> void f(V v) { V.sr(); }
}
