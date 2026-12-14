class T {
    Object o = new pc.A.I() {};
    pc.A a;
    Object b;
    void m(Object x) {}
    void n(Object x, int y) {}
    void t() {
        b = a;
        Object c = a;
        m(a);
        n(a, 1);
        b = a;
        b = new pc.A() {};
        m(new pc.A() {});
        b = (Object) a;
    }
}
