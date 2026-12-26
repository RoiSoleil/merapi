import java.util.*;
final class F<T> { F(T t) { } final class M { } }
record R<T>(T t) { }
record Q(int t) { }
class C2 extends R<String> { }
class C2b extends R { }
class C3 extends Q { }
class A { record S<T>(T t) { } final class V<T> { }
  class C5 extends S<String> { } class C6 extends V<String> { }
  void m() { new F<String>(null) { }; new R<String>("") { }; new R<String>() { void k() { int x = ""; } }; new V<String>(1) { }; new F<>(null) { }; new F<>() { }; new Q(1) { }; new Q() { }; }
  class Y extends String { } class Z extends Optional<String> { } }
