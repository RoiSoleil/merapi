class AN {
    static void m(Object o) {}
    void k() {
        Object a = new Object() { void q() { int u = zz; } };
        m(new Object() { void q() { int u = yy; } });
        Runnable r = new Runnable() { public void run() { nope(); } };
        m(new Runnable() { public void run() { nope2(); } });
    }
}
