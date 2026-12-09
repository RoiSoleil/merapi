class T {
    static <Q> void m(Q q, String... s) {}
    void t() { m("x", 1); }
}
