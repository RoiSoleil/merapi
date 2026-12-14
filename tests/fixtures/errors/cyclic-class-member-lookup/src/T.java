class A extends B {}
class B extends A {}
class C extends A {}
class T {
    void m(Object x) {}
    void t(C c, A a) {
        m(c);
        m(a);
        m(new C());
        Object o1 = c;
        Object o2 = new C();
        Object o3 = new C() {};
        String s = c.toString();
    }
}
