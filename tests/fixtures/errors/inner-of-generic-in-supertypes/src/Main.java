class Main<T> {
    class Inner { }
    interface G<Q> { }
    static class S implements G<T> { }
    static class R<Q extends T> { }
    static class Q { static class S extends Main<String>.Inner implements G<Inner> { S(Main<String> f) { f.super(); } } }
    class N { static class S implements G<Inner> { } }
    interface I extends G<Inner> { }
    enum E implements G<Inner> { }
    record Rec() implements G<Inner> { }
    void m() { interface L extends G<Inner> { } record P() implements G<Inner> { } class K implements G<Inner> { } }
    static void s() { class K implements G<Inner> { } }
}
