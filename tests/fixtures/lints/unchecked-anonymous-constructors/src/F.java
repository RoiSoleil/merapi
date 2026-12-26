import java.util.*;
class F {
 static List raw() { return null; } static <T> List<T> li(T t) { return null; }
 F(List<String> l) { } <T> F(Set<T> t, int i) { } F(int i, List<String>... l) { }
 static class G<T> { G(List<T> l) { } G(T t, List<String> l) { } }
 interface I { }
 void m(boolean b) {
  new F(raw()) { };
  new F((raw())) { };
  new F(b ? raw() : raw()) { };
  new F(b ? raw() : null) { int x; };
  new F(li(raw()) == null ? raw() : null) { };
  new F(new TreeSet(), 1) { };
  new G<String>(raw()) { };
  new G<>(raw()) { };
  new G<>("", raw()) { };
  new G<>("", b ? raw() : raw()) { };
  new G<String>("", b ? raw() : raw()) { };
  new G<String>(b ? raw() : raw()) { };
  F f = new F(switch (1) { default -> raw(); }) { };
  new G<>(b ? raw() : raw()) { };
 }
 enum E { A(raw()), B(raw()) { }, C(true ? raw() : raw()) { }; E(List<String> l) { } }
 class H extends F { H(boolean b) { super(b ? raw() : raw()); } H() { this(1, b() ? raw() : raw()); } H(int i, List<String> l) { super(raw()); } static boolean b() { return true; } }
}
