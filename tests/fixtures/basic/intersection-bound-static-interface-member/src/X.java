interface I { static void m() {} }
interface J { void m(); }
interface K { private void m() {} default void k() {} }
class X {
    <T extends I & J> void f(T t) { t.m(); }
    <T extends J & I> void g(T t) { t.m(); }
    <T extends K & J> void h(T t) { t.m(); }
    <T extends Object & J> void i(java.util.List<? extends T> l) { l.get(0).m(); }
}
