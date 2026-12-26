class Lambdas {
 void a() { Runnable r = () -> { String t = ""; t += "x"; t += "y"; }; r.run(); }
 void c() { Runnable r = () -> { String t = ""; new Object() { void q() { String u = ""; u += 1; } }; t += 1; }; r.run(); }
 Runnable f = () -> { String t = ""; t += "x"; };
 void d() { java.util.function.Supplier<String> r = () -> { String t = ""; return t += "x"; }; r.get(); }
 void e() { String s = ""; { s += 1; } if (s == null) { } }
 void g(boolean b) { String s = ""; if (b) s += 1; else s += 2; }
 void h() { String s = ""; if (false) s += 1; }
 void i() { String s = ""; return; }
 void j() { Runnable r = () -> { Runnable q = () -> { String t = ""; t += "x"; }; q.run(); }; r.run(); }
 private static class P { String a = ""; private String b = ""; Integer c = 1; Object d; void m() { a += 1; b += 1; c += 1; d += ""; } }
 void k() { String s = ""; switch (1) { case 1: s += 1; default: } try { s += 2; } finally { s += 3; } }
}
