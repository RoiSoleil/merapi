import java.util.*;
class Main<T> { static <T> List<T> li(T t) { return null; } static <K> List<K> x(List<? extends K> l) { return null; } static <K> Iterator<K> y(Iterator<? extends K> l) { return null; } static <T> T id(T t) { return t; } static <T> List<T> z(int i, T t) { return null; }
  Main() { } Main(T t) { }
  String a() { return x(nokey); }
  Map<T, T> b() { return y(nokey); }
  Map<T, T> b2() { return li(nokey); }
  Map<String, T> b3() { return x(nokey); }
  List<T> b4() { return y(nokey); }
  T f() { return new Main<>(nokey); }
  T g() { return li(nokey); }
  String h() { return z(1, nokey); }
  String i() { return li(li2(nokey)); } static int li2(Object o) { return 0; }
  <U> Map<U, U> j() { return y(nokey); }
  Map<String, String> k() { return y(nokey); }
  Set<T> l() { return li(nokey); }
}
