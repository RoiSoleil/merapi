class B {
  void m(Missing a, String... args) {}
  void m(Object s, Number... args) {}
  void m(Object s1, String s2) {}
  void n(Object s) {}
  void n(Object s, Missing... args) {}
  B() {}
  B(Missing a, String... args) {}
  B(Object s1, String s2) {}
}
class A {
  void t(B b) {
    b.m(this, "");
    b.m(this, 3);
    b.n(this);
    new B(this, "");
  }
}
