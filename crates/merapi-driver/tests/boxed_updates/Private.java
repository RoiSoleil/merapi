package boxed;
public class Private {
    static class A { private Integer p = 7, q = 8; private static Integer s = 1; private int n; private Integer[] a = {1}; }
    static void a(A y) { y.p++; }
    static void b(A y) { ++y.q; }
    static void c(A y) { A.s++; }
    static void d(A y) { y.n++; y.a[0]++; }
    public static String run() { A y = new A(); a(y); b(y); c(y); d(y); return "" + y.p + y.q + A.s + y.n + y.a[0]; }
}
