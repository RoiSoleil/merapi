class T {
    void m(Runnable r) {}
    void m(java.util.function.Consumer<String> c) {}
    void t() {
        m(() -> { Runnable q = () -> new pc.A.I() {}; });
        m(s -> new pc.A.I() {});
    }
}
