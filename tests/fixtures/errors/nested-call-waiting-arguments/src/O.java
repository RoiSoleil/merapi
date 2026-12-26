import java.util.*; import java.util.function.*;
class O {
 static <T> T id(T t) { return t; } static <T, U> U call(Function<T, U> f, T t) { return f.apply(t); } static <T> T reduce(List<T> l, BinaryOperator<T> f) { return l.get(0); } static <T> T head(List<T> l) { return null; } static <T> T red1(List<T> l, Function<T, T> f) { return null; }
 void m(boolean b, List raw, List<String> l, List<List<String>> ll) {
  int a1 = head(b ? raw : call(O::id, l));
  int a2 = head(b ? raw : id(l));
  int a3 = head(call(O::id, l));
  int a4 = head(b ? l : call(O::id, l));
  int a5 = reduce(b ? raw : l, (x, y) -> x);
  int a6 = reduce(call(O::id, l), (x, y) -> x);
  int a7 = reduce(b ? raw : call(O::id, l), (x, y) -> x);
  int a8 = head(b ? raw : call(q -> q, l));
  int a9 = head(b ? call(q -> q, l) : raw);
  int a0 = head(b ? raw : call((List<String> q) -> q, l));
  Object o = head(b ? raw : call(O::id, l));
  head(b ? raw : call(O::id, l)).zz();
 }
}
