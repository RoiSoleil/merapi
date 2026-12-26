import java.util.*; import java.util.function.*;
class O2 {
 static <T> T id(T t) { return t; } static <T, U> U call(Function<T, U> f, T t) { return f.apply(t); } static <T> T reduce(List<T> l, BinaryOperator<T> f) { return l.get(0); } static <T> T head(List<T> l) { return null; } static <T> T red1(List<T> l, Function<T, T> f) { return null; }
 void m(boolean b, List raw, List<String> l, List<List<String>> ll) {
  int a1 = reduce(b ? l : call(O2::id, l), (x, y) -> x);
  int a2 = reduce(b ? null : call(O2::id, l), (x, y) -> x);
  int a3 = reduce(b ? call(O2::id, l) : raw, (x, y) -> x);
  int a4 = reduce(b ? raw : call(O2::id, l), O2::sel);
  int a5 = reduce(b ? raw : call(q -> q, l), (x, y) -> x);
  int a6 = reduce(b ? raw : id(l), (x, y) -> x);
  int a7 = reduce(b ? null : call(q -> q, l), (x, y) -> x);
  int a8 = reduce((call(O2::id, l)), (x, y) -> x);
  int a9 = reduce(b ? null : call(O2::<List<String>>id, l), (x, y) -> x);
 }
 static String sel(String a, String b) { return a; } static Integer sel(Integer a, Integer b) { return a; }
}
