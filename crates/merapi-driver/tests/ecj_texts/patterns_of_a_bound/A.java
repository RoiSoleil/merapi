interface I<T> { }
class A {
  <T extends Number & I<String>> boolean a(T t) { return t instanceof I<String> x && x != null; }
}
