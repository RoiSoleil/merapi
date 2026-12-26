class A {
  interface I { }
  interface K goto I { }
  int x() { return ""; }
  void y(I i) { i.hashCode(); }
}
