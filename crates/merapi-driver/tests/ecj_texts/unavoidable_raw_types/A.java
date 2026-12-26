import java.util.*;
class P { List raw; static List sraw; List get() { return null; } void m(List l, List<String> k) { } }
class A extends P {
  List own; static final List NIL = null;
  List<String> a = Collections.EMPTY_LIST, b = NIL, c = raw, d = own, e = sraw, f = get(), g = P.sraw, h = (List) raw, i = new ArrayList();
  void m(List l, List<String> k) { List<String> x = l; x = k == null ? Collections.EMPTY_LIST : k; x = k == null ? NIL : k; l.add(1); raw.add(1); own.add(1); get().add(1); Collections.EMPTY_LIST.add(1); }
  void n(List l) { List<String> x = l; q(l); q(raw); q(Collections.EMPTY_LIST); q(own); x = (List<String>) l; x = (List<String>) raw; x = (List<String>) Collections.EMPTY_LIST; Object o = l; x = (List<String>) o; }
  void q(List<String> l) { }
  List<String> r(boolean b) { return Collections.EMPTY_LIST; }
  List<String> s(List<String> l) { List<String>[] t = l.toArray(new List[1]); return b == null ? raw : own; }
}
class R extends A { List<String> z = get(), y = own; }
