public class Main { record R(int a, Object b) {} record N(R r, int c) {}
 static boolean a(Object o) { return o instanceof R(int x, String _); }
 static boolean b(Object o) { return o instanceof R(byte _, _); }
 static boolean b2(Object o) { return o instanceof R(int _, _); }
 static boolean c(Object o) { return o instanceof String _; }
 static boolean d(int o) { return o instanceof byte _; }
 static boolean e(Object o) { return o instanceof int _; }
 static boolean f(Integer o) { return o instanceof int _; }
 static boolean f2(Integer o) { return o instanceof long _; }
 static boolean g(int o) { return o instanceof int _; }
 static boolean h(int o) { return o instanceof Integer _; }
 static boolean i(Object o) { return o instanceof N(R(short _, String _), long _); }
 static boolean j(Object o) { return o instanceof R(Integer _, _); }
 static void k(double o) {
   if (o instanceof double _) o++; }
 static void l(double o) {
   if (o instanceof float _) o++; }
 static void m(Object o) {
   if (o instanceof R(byte _, var y)) o = y; }
 static int n(Object o) { return switch (o) { case R(byte _, String s) when s != null -> 1; case R(byte _, _) -> 3; default -> 2; }; }
 static int p(int o) { return switch (o) { case byte _ -> 1; case float _ -> 3; default -> 2; }; }
 static void q(int o) { boolean z = o instanceof byte _ && o > 2; o = o instanceof byte _ ? 1 : 2; f(o instanceof byte _ ? 1 : 2); }
 static void r(int o) {
   while (o instanceof byte _)
     o++; }
 static void s(int o) {
   if (o instanceof int x)
     o++; }
 static boolean ma(Object[] o) { return o[0]
    instanceof
     String s
     && s != null; }
 static int mb(Object[] o) {
   if (
     o[0]
       instanceof R(
          byte x,
          String y) && x > 2)
     return x;
   return o[1]
     instanceof
       R(var x,
         var y) ? x
     : 3; }
 static void mc(Object[] o) {
   while (o[0]
     instanceof
        Integer i)
     o[0] = o[1]; }
 static String md(float o) { if (!(o instanceof Float _)) return "n"; return "u"; }
}
