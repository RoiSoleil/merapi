class AO {
    void k() {
        new Object() { }.nope();
        int x = new Object() { }.ff;
        var v = new Object() { };
        v.nope2(); int y = v.gg;
        Object o = new Object() { int z = this.hh; void w() { this.nope3(); AO.this.nope4(); } };
        Object p = new Object() { class In { void w() { nope5(); } } };
    }
}
class AP {
    static void m(Object o) {}
    void k() {
        Object a = new Object() { Missing f; void q() { Runnable r = this::nope; Runnable s = AP.this::nope; } };
        Object b = new Object() { class In { } void z() { int i = new In().hh; } };
    }
}
