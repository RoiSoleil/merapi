import ext.Gone;
class Q {
  @Gone("a") void a() {}
  class N { @Gone("b") void b() {} }
  void c() { new Object() { @Gone("c") void c() {} }; }
}
