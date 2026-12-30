class A {
  static class X<T> { X() {} <Q> X(Q q) {} class Y<U> { Y(U u) {} } }
  X<String> p = new <String>X<>();
  X<String> q = new <String, Integer> X<>(1);
  X<String>.Y<String> y = new X<>().new Y<>("");
}
