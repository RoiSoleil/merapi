package p;
import java.util.*;
class Y {
  void f(boolean b) {
    var l = Arrays.asList(new q.A1(), new q.A2());
    List<? extends Exception> m = Arrays.asList(new q.A1(), new q.A2());
    var c = b ? new q.A1() : new q.A2();
    var n = Arrays.asList(c, c);
    for (var w : Arrays.asList(c, c)) w.hashCode();
  }
}
