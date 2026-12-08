class U {
    record @A [] f;
    void m(record @A [] p) {}
    record @A [] n() { return null; }
    void o() {
        record @A [] l = null;
        Object c = (record @A []) null;
    }
    @java.lang.annotation.Target(java.lang.annotation.ElementType.TYPE_USE)
    @interface A {}
}
