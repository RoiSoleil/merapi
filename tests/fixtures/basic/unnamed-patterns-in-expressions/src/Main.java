public class Main { record R(int a, Object b) {} record N(R r, int c) {}
 static boolean a(Object o) { return o instanceof R(int x, String _); }
 static boolean b(Object o) { return o instanceof R(int _, _) && o != null; }
 static int c(Object o) { return o instanceof N(R(int _, String _), int x) ? x : 2; }
 static void d(Object o) { if (o instanceof R(int _, var y)) o = y; while (o instanceof String _) o = 1; }
 static int e(Object o) { return switch (o) { case R(int _, String s) when s != null -> 1; case R(int _, _) -> 3; case String _ -> 4; default -> 2; }; }
 static void f(Object o) { if (!(o instanceof String _)) return; boolean z = o instanceof String _ || o instanceof Integer _; int y = 3; }
 public static void main(String[] v) { R r = new R(1, "s"); System.out.println(a(r) + " " + b(r) + " " + c(new N(r, 4)) + " " + e(r) + " " + e("x")); d(r); f(2); }
}
