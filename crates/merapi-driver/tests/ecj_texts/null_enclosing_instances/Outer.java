class Outer {
    class In { In(int i) {} In() {} }
    Outer next;
    int n() { return 0; }
    void nothing() { Outer m = null; Object o = m.new In(); o.hashCode(); m.n(); }
    void argument() { Outer m = null; Object o = m.new In(m.n()); o.hashCode(); }
    void maybe(boolean b) { Outer m = b ? this : null; Object o = m.new In(); o.hashCode(); m.n(); }
    void field(Outer m) { if (m == null) { } Object o = m.next.new In(); o.hashCode(); }
}
