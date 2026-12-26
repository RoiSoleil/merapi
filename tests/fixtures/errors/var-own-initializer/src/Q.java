import java.util.function.*;
class Q {
 static <A, B> B ap(Function<A, B> f, A a) { return null; } static <T> T id(T t) { return t; }
 void m(int p) {
  { var x = ap(x -> x, 1); }
  { Object x = ap(x -> x, 1); }
  { var x = (Function<Integer, Integer>) x -> x; }
  { var x = id(ap((Integer x) -> x, 1)); }
  { var x = (Runnable) () -> { int x = 1; }; }
  { var x = new Object() { int y(int x) { return x; } }; }
  { var y = ap(p -> p, 1); }
  { var x = 1; var z = ap(x -> x, 1); }
  for (var x = ap(x -> x, 1); ; ) { break; }
 }
}
