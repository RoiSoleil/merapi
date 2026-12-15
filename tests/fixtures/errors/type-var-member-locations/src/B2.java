interface I2 { static void sm() {} default void dm() {} }
class A2 { private void p() {} static void st() {} }
class B2 {
    <T extends A2 & I2> void g(T t) { t.sm(); t.dm(); t.p(); t.st(); T.st(); }
    void h(java.util.List<? extends A2> l) { l.get(0).p(); }
    <T extends A2 & I2> void m(java.util.List<? extends T> l) { l.get(0).sm(); }
}
