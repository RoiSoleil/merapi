public class O<T> {
  private T v; private T[] arr; private static Object s;
  O(T v) { this.v = v; }
  static class I {
    String f(O<Integer> o) { o.v++; ++o.v; o.v += 2; int x = o.v--; o.v *= 3; return o.v + " " + x; }
    String g(O<String> o) { o.v += "x"; o.v += 1; return o.v; }
    String h(O<Long> o) { o.v <<= 2; long y = o.v++; return o.v + " " + y; }
  }
  public static void main(String[] a) { I i = new I(); System.out.println(i.f(new O<>(5))); System.out.println(i.g(new O<>("a"))); System.out.println(i.h(new O<>(3L))); System.out.println(new q.Sub().run()); }
}
