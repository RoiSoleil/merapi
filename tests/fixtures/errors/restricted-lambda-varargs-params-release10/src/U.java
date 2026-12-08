class U {
    interface F { void f(Object... o); }
    interface G { void g(Object a, Object b, Object c); }
    void m() {
        F a = (record... x) -> {};
        F b = (sealed... y) -> {};
        F c = (var... z) -> {};
        G d = (int p, q, record[] r) -> {};
        G e = (var p, record[] q, record[] r) -> {};
        G f = (record[] p, q, record... r) -> {};
        G g = (@Deprecated record @A ... p) -> {};
    }
    @interface A {}
}
