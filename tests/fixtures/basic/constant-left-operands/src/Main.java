class Main { public static void main(String[] args) { System.out.println("ok"); }
    static final boolean D = true, F = false; static boolean ok(Object o) { return true; } boolean f;
    boolean a(Object o) { return D && ok(o); } boolean b(Object o) { return F || ok(o); } boolean c(Object o) { return !F && ok(o); }
    static <T> boolean d(T x) { return true && ok(x); } static <T> boolean e(T x) { return D && e(x); } static <T> T id(T x) { return x; } static <T> boolean g(T x) { return true; }
    boolean h(Object o) { boolean r; return D && (r = ok(o)); } boolean i(Object o) { return D && f; } boolean j(Boolean o) { return D && o; } boolean k(boolean o) { return D && (o || f); } boolean l(boolean o) { return D && !o; }
    boolean m(Object o) { return D && g(o); } boolean n(Object o) { return D && Main.<Object>g(o); } boolean o(boolean o) { boolean z = D && o; z = F || z; return z & (D && f); } void p(boolean o) { ok(D && o); ok(D && g(1)); f = D && g(2); }
    boolean q(Object o) { return D && o instanceof String; } boolean r(int o) { return D && o > 1; } Boolean s(Object o) { return D && ok(o); } boolean t(Object o) { return D && F || ok(o); } boolean u(Object o) { return D && id(o) == null; } boolean v(Object o) { return D && id(true); }
}
