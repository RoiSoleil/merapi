import ext.Gone;
class Q {
  @interface Known { int v(); }
  @Known(nope()) int f;
  @Known(-more) int g;
  @Gone(x = nope, y = {1, more}) int d;
  @Gone(@Missing(z = deep)) int e;
  @Gone("a") void a() {}
  class N { @Gone("b") void b() {} }
  void c() { new Object() { @Gone("c") void c() {} }; }
}
