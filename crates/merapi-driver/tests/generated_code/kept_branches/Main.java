package kept_branches;
public class Main { static final boolean T = true, D = false; static void p(Object o) { System.out.print(o + " "); }
 static void a(boolean b) { p(b ? T ? Integer.valueOf(3) : null : T ? Integer.valueOf(3) : null); }
 static void c(boolean b, String s) { p(b ? T ? null : s : T ? null : s); }
 static void d(boolean b, String s) { p(T ? null : s); }
 static void e(int x, String s) { p(switch (x) { case 5 -> T ? null : s; default -> T ? null : s; }); }
 static void f(int x) { p(switch (x) { case 5 -> T ? Integer.valueOf(3) : null; default -> T ? Integer.valueOf(3) : null; }); }
 static Object g(boolean b, String s) { return b ? T ? null : s : s; }
 static Object h(boolean b, String s) { return b ? s : D ? s : null; }
 static Object i(boolean b, String s) { return b ? T ? s : 1 : 2; }
 static Object j(boolean b, String s) { return b ? "a" : 2; }
 static void k(boolean b, long l) { p("v" + (T ? (D ? (int) l : 2) : 3L)); p("w" + (D ? 1.5 : (T ? 2 : l))); p("x" + (T ? 'c' : l)); }
 static void l(int x) { p((T ? "" + x : "q") + "r"); String t = "t"; t += T ? "a" + x : "q"; p(t); CharSequence c = D ? "z" : "b" + x; p((T ? c : "y") + "s"); }
 static void m(int x) { try { int k = T ? null : 3; p(k); } catch (NullPointerException e) { p("npe"); } }
 static void n(int x) { p(x > 1
   ? T
     ? Integer.valueOf(3)
     : null
   : D
     ? null
     : "o" + x); }
 public static void main(String[] a) { l(4); m(1); n(1); n(2); a(true); c(true, "s"); d(true, "s"); e(5, "s"); f(5); p(g(true, "s")); p(h(false, "s")); p(i(true, "s")); p(j(false, "")); k(true, 4); } }
