interface V<R, P> { R visit(A a, P p); R visit(B b, P p); R two(A a, P p, P q); R two(B b, P p, P q); }
class A {}
class B extends A {
  <R, P> R accept(V<? extends R, ? super P> v, P data) { return v.visit(this, data); }
  <R, P> R accept2(V<R, ? super P> v, P data) { return v.two(this, data, data); }
  R3 accept3(V<?, ? extends Number> v) { v.visit(this, null); return null; }
}
class R3 {}
