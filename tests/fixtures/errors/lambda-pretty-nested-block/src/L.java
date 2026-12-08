class L {
    void m(int r) {}
    void t() { m(() -> { { int x = 1; } }); m(() -> { }); }
}
