import java.util.*;
class P1 {
 static List raw() { return null; } static void k(String s) { } static <T> T mx(Collection<? extends T> c, Comparator<? super T> d) { return null; }
 void m(int i, boolean b, Map<String, Integer> m) {
  k(mx(raw(), String::compareTo));
  k(mx(raw(), switch (i) { case 1 -> String::compareTo; default -> Comparator.naturalOrder(); }));
  k(mx(raw(), b ? String::compareTo : Comparator.naturalOrder()));
  k(mx(raw(), b ? Comparator.naturalOrder() : String::compareTo));
  k(mx(raw(), b ? String::compareTo : String::compareTo));
  k(mx(raw(), b ? (String x, String y) -> 1 : Comparator.naturalOrder()));
  k(mx(raw(), (String x, String y) -> 1));
  m.put(mx(raw(), b ? String::compareTo : Comparator.naturalOrder()), 1);
  k(mx(List.of(), b ? String::compareTo : Comparator.naturalOrder()));
 }
}
