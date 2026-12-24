import java.util.*; import java.util.function.*;
class Main { interface F<A extends Number> { void f(A a); } interface G<A, B extends List<A>> { void g(A a, B b); } interface P<A> { A p(A a); }
 static void c(Consumer<? super Integer> c) {} static void e(Consumer<? extends Number> c) {} static <T> void t(Consumer<? super T> c, T t) {} static <T> void u(List<T> l, Consumer<? super T> c) {}
 static void o(Consumer<? super Integer> c) {} static void o(Supplier<? extends Integer> c) {} static void f(F<?> f) {} static void g(G<?, ?> g) {} static void p(P<? super Integer> p) {} static void fn(Function<? super String, ? extends Number> f) {}
 void m(boolean b, Object x) {
  List.of(1).forEach((String s) -> { });
  c((String s) -> { });
  c((Number s) -> { });
  c((Object s) -> { });
  c((int s) -> { });
  c((Long s) -> { });
  c((Integer s, String t) -> { });
  c((var s) -> { });
  e((String s) -> { });
  e((Object s) -> { });
  e((Integer s) -> { });
  t((String s) -> { }, 1);
  t((Number s) -> { }, 1);
  u(List.of(1), (String s) -> { });
  u(List.of(1), (Number s) -> { });
  o((String s) -> { });
  o((Number s) -> { });
  f((String s) -> { });
  f((Integer s) -> { });
  g((String s, List<String> l) -> { });
  g((String s, List<Integer> l) -> { });
  g((String s, ArrayList<String> l) -> { });
  p((String s) -> s);
  p((Number s) -> s);
  fn((Integer s) -> 1);
  fn((Object s) -> 1);
  fn((Object s) -> "");
  Consumer<? super Integer> a = (String s) -> { };
  Consumer<? super Integer> a2 = (Number s) -> { };
  Consumer<? extends Number> a3 = (String s) -> { };
  Consumer<?> a4 = (String s) -> { };
  Function<? super Integer, ?> a5 = b ? (String s) -> s : (Integer s) -> s;
  x = (Consumer<? super Integer>) (String s) -> { };
  x = (Consumer<? super Integer> & java.io.Serializable) (String s) -> { };
  x = new Object[] { (Consumer<? super Integer>) (List<String> s) -> { } };
  Supplier<Consumer<? super Integer>> a6 = () -> (String s) -> { };
  Consumer<? super List<? extends Number>> a7 = (List<Integer> s) -> { };
  Consumer<? super List<? extends Number>> a8 = (List<? extends Number> s) -> { };
  Consumer<? super Integer>[] a9 = new Consumer[] { (String s) -> { } };
  Consumer<? super Integer>[] b1 = { (String s) -> { } };
  Map<String, Integer> mp = new HashMap<>();
  mp.forEach((Integer k, Integer v) -> { });
  mp.forEach((String k, Integer v) -> { });
  mp.computeIfAbsent("", (Integer k) -> 1);
  mp.computeIfAbsent("", (Object k) -> 1);
  mp.entrySet().stream().map((Map.Entry<String, String> z) -> z.getKey()).toList();
  List.of(1).stream().filter((String s) -> true).count();
  List.of(1).stream().map((String s) -> s).count();
  List.of(1).stream().reduce((String s, Integer t) -> 1);
  Optional.of("").ifPresent((Integer i) -> { });
  Optional.of("").map((Integer i) -> i).get();
  Comparator<? super String> q = (Integer i, Integer j) -> 0;
  List.of("").sort((Integer i, Integer j) -> 0);
 }
 Consumer<? super Integer> r() { return (String s) -> { }; }
 Consumer<? super Integer> fld = (String s) -> { };
}
