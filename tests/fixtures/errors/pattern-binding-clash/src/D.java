class D {
    record P2(Object a, Object b) {}
    record P6(Object a, Object b) {}
    record P1(Object a) {}
    void m(Object p) {
        if (p instanceof P2(var v, var v));
        if (p instanceof P6(P2(var v1, var v2), P2(var v1, var v3)));
        if (p instanceof P6(P1(var w), var w));
        if (p instanceof P6(var u, P1(var u)));
        if (p instanceof P6(P1(P1(var t)), P1(var t)));
    }
}
