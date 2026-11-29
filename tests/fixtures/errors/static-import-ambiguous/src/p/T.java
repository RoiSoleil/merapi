package p;

import static p.A.m;
import static p.B.m;

class A {
  static void m(String s) {}

  static void m(int i) {}
}

class B {
  static void m(String s) {}
}

class T {
  void f() {
    m("x");
    m(1);
  }
}
