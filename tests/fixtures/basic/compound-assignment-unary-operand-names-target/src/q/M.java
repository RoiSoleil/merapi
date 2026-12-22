package q;
public class M extends p.B {
    int bump() { x += 100; return 1; }
    static int sb() { s += 100; return 1; }
    int bb() { b += 50; return 1; }
    boolean zz() { z = !z; return false; }
    int ts() { t = "u"; c++; return 1; }
    class N {
        void a() { x += -x + bump(); }
        void b() { x += +x + bump(); }
        void c() { x += ~x + bump(); }
        void d() { s += -s + sb(); }
        void e() { b += -b + bb(); }
        void f() { z ^= !z | zz(); }
        void g() { x += -(x) + bump(); }
        void h() { x += -(int) x + bump(); }
        void i() { x += -(long) x + bump(); }
        void j() { x += x + bump(); }
        void k() { x += -M.this.x + bump(); }
        void l() { b += +b + bb(); }
        void m() { x += -(x + 1) + bump(); }
        void n() { t += -c + ts() + t; }
        void o() { x += (x = 3) + x; }
        void p() { x += new Object() { int f() { return -x + bump(); } }.f(); }
        void q() { x += new Object() { int f() { return bump() + new Object() { int g() { return x++; } }.g(); } }.f(); }
        void r() { x += ((java.util.function.IntSupplier) () -> -x + bump()).getAsInt(); }
        void s() { x += switch (bump()) { case 1 -> { x++; yield 3; } default -> -x; }; }
        void t() { x += new M().x++ + bump(); }
        void u() { x += (int) +(double) x + bump(); }
        void v() { x += new Object() { class I { int f() { return -x + bump(); } } }.new I().f(); }
        void w() { x += -x; }
        void y() { x <<= -x + bump(); }
        void z() { x += (bump() == 1 ? -x : x++); }
    }
    public static void main(String[] a) throws Exception {
        for (char k = 'a'; k <= 'z'; k++) {
            M m = new M(); s = 7; M.N n = m.new N();
            N.class.getDeclaredMethod("" + (k == 'x' ? 'w' : k)).invoke(n);
            System.out.println(k + " " + m.x + " " + s + " " + m.b + " " + m.z + " " + m.t + " " + (int) m.c);
        }
    }
}
