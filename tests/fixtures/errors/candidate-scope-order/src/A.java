public class A {
  static class B {
    void f(Integer a) {}

    void f(Long a) {}

    void h(Object a, String b) {}

    void h(String a, Object b) {}
  }

  static class C extends B {
    void f(Short a) {}

    void f(Byte a) {}

    void h(CharSequence a, String b) {}
  }

  static void m(int a, Runnable r) {}

  static void m(long a, Runnable r) {}

  static void m(double a, Runnable r) {}

  static void k(Object a, String b) {}

  static void k(String a, Object b) {}

  static void k(CharSequence a, String b) {}

  void t(C c) {
    m("x", null);
    c.f("x");
    Math.abs("x");
    c.h("a", "b");
    k("a", "b");
    System.out.println(null);
  }
}
