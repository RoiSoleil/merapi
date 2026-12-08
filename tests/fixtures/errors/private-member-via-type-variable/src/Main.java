class Main {
    private int field;

    private void m() {}

    <T extends Main> void test(T t) {
        t.m();
        int x = t.field;
        Runnable r = t::m;
    }

    void ok(Main m) {
        m.m();
        int x = m.field;
    }
}
