package p;
class A {
  void m() {
    class L {
      class B {}
      interface B {}
    }
    Object o = new Object() {
      class C {}
      enum C {}
    };
  }
  Runnable r = new Runnable() {
    public void run() {}
    class D {}
    class D {}
  };
}
