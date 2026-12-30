class Use {
    interface SAM { void m(); }
    void test(C c) { SAM s = c::m; }
}
