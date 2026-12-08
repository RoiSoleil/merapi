class E {
    record P(int x) {}
    record Q(Object a, Object b) {}
    void m(Object p) {
        if (p instanceof P(var v1, var v2));
        if (p instanceof P(int v1, Unresolvable v2));
        if (p instanceof P(int v1, String v2, var v3));
        if (p instanceof Q(String s) && p instanceof String s);
        if (!(p instanceof String s) || p instanceof Integer s);
    }
}
