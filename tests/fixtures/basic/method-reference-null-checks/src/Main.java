import java.util.function.*;
class Main { public static void main(String[] args) { System.out.println("ok"); }
    class E<T> { T x(T t) { return t; } } static class P { int p() { return 1; } } static final String K = "k"; Main me;
    void m(IntSupplier s) { } void m(Supplier<Integer> s) { } void n(IntSupplier s) { }
    void a() { IntSupplier s = (new P())::p; }
    void b() { IntSupplier s = new P()::p; }
    void c() { Function<Short, Short> f = (new E<Short>())::x; }
    void d() { Function<Short, Short> f = new E<Short>()::x; }
    void e() { IntSupplier s = "abc"::length; }
    void f() { n("abc"::length); }
    void g() { m("abc"::length); }
    void h() { m(("abc")::length); m(K::length); }
    void i() { m(new P()::p); m((new P())::p); }
    void j() { n(new P()::p); n((new P())::p); n((this)::hashCode); n(this::hashCode); n(super::hashCode); }
    void k() { m((this)::hashCode); m(((this))::hashCode); m(this.me::hashCode); m(Main.this::hashCode); n((Main.this)::hashCode); }
    void l(boolean b) { IntSupplier s = b ? "abc"::length : ("ab" + "c")::length; Object o = (IntSupplier) "x"::length; IntSupplier t = K::length; n(K::length); }
    void o(P q) { m(q::p); n(q::p); m(((P) q)::p); IntSupplier s = new int[] { 1 }::hashCode; m(new int[1]::hashCode); m((q == null ? q : new P())::p); }
}
class N2 { static final String K = "k";
  boolean c(String t) { final String z = "zz"; java.util.function.Predicate<Object> p = z::equals, q = "a"::equals, r = N2.K::equals, s = (z + K)::equals; java.util.function.Supplier<Main.P> u = Main.P::new; return p.test(t) | q.test(t); } }
