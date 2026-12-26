import java.util.*;
import java.util.function.*;
class N {
  static <T> T id(T t) { return t; }
  static <T, U> U call(Function<T, U> f, T t) { return f.apply(t); }
  static <T> T reduce(List<T> l, BinaryOperator<T> f) { return l.get(0); }
  static Object m(boolean b, List raw, List<String> l) {
    return id(reduce(b ? raw : call(N::id, l), (x, y) -> x));
  }
}
