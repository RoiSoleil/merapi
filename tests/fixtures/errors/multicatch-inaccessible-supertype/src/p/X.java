package p;
import java.util.*;
class X {
  static void g(int i) throws q.A1, q.A2 { }
  void f() { try { g(0); } catch (q.A1 | q.A2 e) {
    var n = Arrays.asList(e, e);
    Object o = Arrays.asList(e, e);
    o = List.of(e, e);
  } }
}
