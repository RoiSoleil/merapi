import java.util.List;
class Rc {
  interface B<X> {
    <T> X get(T t);
    <T> List<X> list(T t);
    <T> T own(T t);
  }
  static void none() { }
  void m(B<?> b, B<? extends Number> c) {
    none(b.get(1));
    none(b.list(1));
    none(c.get(""));
    none(c.list(""), b.own(1));
  }
}
