import java.util.*; import java.util.function.*;
class Y1 {
 static <A, B> B ap(Function<? super A, ? extends B> f, A a) { return f.apply(a); } static <Q> Q id(Q q) { return q; }
 static <T> T last(Collection<? extends T> l) { return null; } static <T> List<T> cp(Collection<? extends T> l) { return null; }
 static List<String> ls() { return null; }
 static class R1 { } static class R2 { }
 static <T> R1 w(T a) { return null; } static <T extends Comparable<T>> R2 w(T a) { return null; }
 static R1 k(Object a) { return null; } static R2 k(String a) { return null; }
 static R1 o(Object a) { return null; } static R2 o(char[] a) { return null; }
 void m(boolean b) {
  w(ap(x -> x, "a")).z1();
  w(id(ap(x -> x, "a"))).z2();
  w(last(ap(x -> x, ls()))).z3();
  w(last(cp(ap(x -> x, ls())))).z4();
  w(last(cp(ls()))).z5();
  w(ap(x -> 1, "a")).z6();
  k(ap(x -> 1, "a")).z7();
  k(ap(x -> x, "a")).z9();
  o(ap(x -> x, "a")).z10();
  o(ap(b ? x -> x.length() : String::length, "a")).z12();
  o(ap(b ? x -> 1 : x -> 2, "a")).z13();
  o(ap(String::length, "a")).z14();
  o(ap((String x) -> 1, "a")).z15();
  w(ap(String::length, "a")).z16();
  w(ap((String x) -> 1, "a")).z17();
  k(last(cp(ap(x -> x, List.of(1))))).z18();
 }
}
