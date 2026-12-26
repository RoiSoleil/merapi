import java.util.List;
class Rg {
  static void none() { }
  static <T> int unbox(T t) { return 1; }
  static <T> T id(T t) { return t; }
  static <T> List<T> list(T t) { return null; }
  static <T> List<String> names(T t) { return null; }
  static <T> T[] array(T t) { return null; }
  void m() {
    none(unbox("s"));
    none((unbox("s")));
    none(names(1), list(1), array(1));
    none(id(unbox("s")), unbox(id("s")));
    unknown(unbox(1), names(2), id(3));
    new Rg(unbox("s"), id("t"));
  }
}
