class U {
    interface G { void g(Object... a); }
    void m(record @A ... p) {}
    void n(record... p) {}
    void o() {
        G g = (record @A ... p) -> {};
        G h = (@A record @A ... p) -> {};
        G i = (record @A [] p) -> {};
    }
    @java.lang.annotation.Target(java.lang.annotation.ElementType.TYPE_USE)
    @interface A {}
}
