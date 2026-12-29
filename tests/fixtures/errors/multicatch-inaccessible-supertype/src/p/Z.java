package p;
import java.util.*;
class Z {
  void f(boolean b) {
    var c = b ? new q.A1() : new q.A2();
    for (var w : List.of(c)) w.hashCode();
  }
  void g(boolean b) {
    var c = b ? new q.A1() : new q.A2();
    for (var w : List.of(c)) { }
    for (Exception w : List.of(c)) { }
  }
}
