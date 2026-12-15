class E {
    boolean x;
    boolean a() { return "" == null; }
    boolean b() { return null != ""; }
    void c() { if ("" == null) System.out.println(); }
    boolean d() { return "a" + "b" == null; }
    boolean e() { return (Object) "" == null; }
    boolean f() { return null == null; }
    boolean g() { return "" == null && x; }
    boolean h() { return "" != null && x; }
    boolean i() { return "" == null || x; }
    boolean j() { return x && "" == null; }
    void k() { if ("" != null && x) System.out.println(1); else System.out.println(2); }
    int l() { return "" == null ? 1 : 2; }
    void m() { while ("" == null) { System.out.println(); } }
    void n() { for (; null == null;) { if (x) break; } }
    void o() { do { } while ("" == null); }
    boolean p() { return !("" == null); }
    void q() { if ("" == null || null == null) System.out.println(3); }
    boolean r() { return ("" == null) == x; }
    int s() { return ("" == null && x) ? 1 : 2; }
}
