package pc;
class X {
    void foo(Object o) {}
    void foo(String s) {}
    void m() { foo(new Outer$Q(){}); }
}
