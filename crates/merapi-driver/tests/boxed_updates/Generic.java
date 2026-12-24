package boxed;
import java.util.*;
public class Generic {
    static class A<T> { T t; Integer i = 1; T[] a; List<T> l; A<T> self() { return this; } }
    A<Integer> f = new A<>();
    static A<A<Integer>> sf = new A<>();
    static void a(A<A<Integer>> y) { y.t.t++; }
    static void b(A<A<Integer>> y) { y.t.i++; }
    static void c(A<Integer> y) { y.t++; }
    static void d(A<Integer> y) { y.self().t++; }
    void e() { f.t++; this.f.t--; }
    static void g(A<Integer[]> y) { y.t[0]++; }
    static void h(A<Integer> y) { y.a[y.i]++; }
    static int k(A<A<Integer>> y) { return y.t.t++; }
    static void m(A<A<Integer>> y) { ++y.t.t; y.t.t += 2; }
    static void n(A<A<Integer>> y) { (y.t).t++; (y.t.t)++; ((y.t).t)--; }
    static void o() { sf.t.t++; Generic.sf.t.i--; }
    static void p(A<A<Integer>> y) { for (y.t.t = 0; y.t.t < 3; y.t.t++) { } }
    static void q(A<A<Integer>> y) { Runnable r = () -> y.t.t++; r.run(); }
    static void r(A<A<A<Integer>>> y) { y.t.t.t++; y.t.t.i++; y.self().t.t.t--; }
    static void s(Object o) { ((A<Integer>) o).t++; }
    static int u(Object o) { switch (1) { case 1: return ((A<Integer>) o).t++; default: return 0; } }
    public static String run() { A<A<Integer>> y = new A<>(); y.t = new A<>(); y.t.t = 1; a(y); b(y); c(y.t); d(y.t); k(y); m(y); n(y); s(y.t); u(y.t); q(y); return "" + y.t.t + y.t.i; }
}
