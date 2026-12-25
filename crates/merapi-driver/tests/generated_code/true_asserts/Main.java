package true_asserts;
public class Main { static final boolean T = true, D = false; static int n; static boolean ok(int x) { n += x; return x > 0; }
 static class A { void m(int x) { assert ok(x) || T; assert T || ok(x); } }
 static class B { void m(int x) { assert T || ok(x) : "b" + x; } }
 static class C { void m(int x) { assert T ? T || ok(x) : ok(x); assert !(D && ok(x)); } }
 static class E { void m(int x) { assert ok(x); } }
 static class F { void m(int x) { Runnable r = () -> { assert T || ok(x); }; r.run(); } }
 interface G { static void m(int x) { assert T || ok(x); } }
 public static void main(String[] a) { new A().m(1); new B().m(1); new C().m(1); new E().m(1); new F().m(1); G.m(1); System.out.println(n); } }
