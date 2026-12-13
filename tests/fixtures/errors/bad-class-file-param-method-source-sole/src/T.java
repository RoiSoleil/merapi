class T {
    void m(pc.K a) {}
    void n() {
        m(true);
        m("x");
        m(1);
        m(null);
    }
}
