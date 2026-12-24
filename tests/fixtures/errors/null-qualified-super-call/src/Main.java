class Main {
    class A { int a; }
    class C extends A { C() { null.super(); } }
    class D extends A { D(Main n) { (null).super(); } }
    void m() { Object o = null.new A(); }
}
