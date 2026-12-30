class A {
  static void v() {} void a(Object o) {} void c(Object... o) {} void d(String s, int i) {} <T> void e(T t) {}
  A(Object o) {} A() {}
  void t() {
    a(v()); c(1, v()); d("", v()); e(v()); new A(v()); System.out.println(v());
    assert v(); assert true : v(); synchronized (v()) {} if (v()) {} Object o = v(); o = (Object) v();
    for (Object q : v()) {} switch (v()) {} while (v()) {} int[] i = {1}; i[v()] = 1;
    throw v();
  }
}
