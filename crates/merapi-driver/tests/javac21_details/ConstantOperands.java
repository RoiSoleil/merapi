class Cc4 {
    static final boolean D = true, F = false; static boolean ok(Object o) { return true; } int n;
    void a(Object o) {
        if (D && ok(o)) n++;
        if (D &&
            ok(o)) n++;
        while (D && ok(o)) { n++; break; }
        for (; D
            && ok(o); ) n++;
        if (F || ok(o) && D && ok(null)) n++; else n--;
        do { n++; } while (D && ok(o));
        n = D && ok(o) ? 1 : 2;
        assert D && ok(o);
        if (!(D && ok(o))) return;
        if (F && ok(o)) n = 4;
        if (D || ok(o)) n = 5;
        while (F || ok(o)) n++;
        Runnable r = () -> { if (D && ok(o)) n++; boolean z = D && ok(o); };
        if (D && n > 3 && ok(o)) n++;
        boolean q = F
            || ok(o);
        if (D && (n > 3 || ok(o))) { n++; }
        if (D && ok(new Object() { }) || ok(1)) n++;
    }
    boolean b(Object o) { return D
         && ok(o); }
    boolean c(Object o) {
        return ok(o)
            && D;
    }
}
class Cc5 { static void p(boolean b) { } final boolean K = true; void a(Object o) { Runnable r = () -> { p(K); }; Runnable s = () -> { final boolean L = true; boolean z = L && Cc4.ok(null); boolean w = !L && Cc4.ok(o); }; final boolean M = true; Runnable t = () -> { boolean z = M && Cc4.ok(null); }; } boolean b() { return K && Cc4.ok(null); } boolean c() { return this.K && Cc4.ok(null); } }
