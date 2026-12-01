import java.util.*;
class C<T, U extends List<T>> implements Iterable<U> {
  public Iterator<U> iterator() { return null; }
}
class M {
  static <G extends C<String, ?>> int f(G g) {
    int n = 0;
    for (List<String> e : g) { n += e.get(0).length(); }
    return n;
  }
  static <G extends C<String, ?>> int h(G g) {
    int n = 0;
    for (var e : g) { n += e.get(0).length(); }
    return n;
  }
  static int k(C<String, ?> c) {
    int n = 0;
    for (List<String> e : c) { n += e.get(0).length(); }
    return n;
  }
}
