class T {
    void m(Runnable r) {}
    void t() {
        m((() -> new pc.A.I() {}));
        Object o = new pc.A.I() {};
        m((String s) -> { Object p = new pc.A.I() {}; });
    }
    void m(java.util.function.Consumer<String> c) {}
}
