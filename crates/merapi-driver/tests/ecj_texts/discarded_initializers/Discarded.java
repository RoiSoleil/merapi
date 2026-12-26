class Discarded { private int f; private static int g; int h;
 void a(int p) { int q = 7 / p++; }
 void b(int p) { double q = 7.0 / p++; }
 void c(int p) { boolean q = p++ > 1 && p++ < 3; }
 void d(int p) { int q = p > 1 ? p++ : 2; }
 void e(int p, int r) { int q = h > 1 ? p++ : r--; }
 void f(int p) { int q = p++; foo(q++); }
 void g(int p) { int q = p++; foo(q); }
 void h(int p) { Integer q = p++; }
 void i(Integer p) { int q = p++; }
 void j(int p) { int q = -p++; int r = ~q--; }
 void k(int p) { byte q = (byte) p++; }
 void l(int p) { String q = "a" + p++; }
 void m(int p) { int[] q = { p++ }; }
 void n(int p) { int q = foo(p++); }
 void o(int p) { Object q = p++; q = null; }
 void p() { int q = f++; int r = g += 2; }
 void q(int p) { boolean q = !(p++ > 1); boolean r = p-- == 1; }
 void r(int p) { final int q = p++; int x = 1, y = x++, z = y++; }
 void s(int p) { Runnable s = () -> { int q = p; int t = 1; int u = t++; }; }
 void t(int p) { int q = switch (p) { default -> p++; }; }
 void u() { for (int i = 0, j = i++; ; ) { } }
 void v(int p) { if (h > 0) return; else { int q = p++; } }
 void w(int p) { long q = p++ + 1L; }
 void x(int p) { int q = (int) (long) p++; }
 void y(int p) { int q = p++, q2 = p; }
 void z(long p) { int q = 1 << p++; boolean b = true & p++ > 1 | false; }
 { int p = 0; int q = p++; }
 static int k = 1;
 int foo(int x) { return x; }
}
class Blank { void d(int p) { int q = 1; try { } catch (RuntimeException e) { } final int z = 1; z = 2; } }
