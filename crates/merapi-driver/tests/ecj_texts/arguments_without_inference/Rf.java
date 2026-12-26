class Rf {
  static void none() { }
  static void one(int a) { }
  static <T> T id(T t) { return t; }
  Rf(int a) { }
  void m() {
    none(id("a"));
    none(id("a"), 1);
    one(id("a"));
    one(1, id(id(2)));
    unknown(id("a"), x -> x);
    this.none((id("b")));
    new Rf(1, id("c"));
  }
}
