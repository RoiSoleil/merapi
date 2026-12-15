interface I { static void sm() {} default void dm() {} }
class B1 {
    <T extends Object & I> void f() { T.sm(); }
    <T extends Object & I> void g(T t) { t.sm(); }
    <T extends I> void h() { T.sm(); }
    <T extends I> void k(T t) { t.sm(); }
}
