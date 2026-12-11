class T {
    void m(boolean b) {
        pc.G.dR(b ? () -> {} : () -> {}, "x");
    }
}
