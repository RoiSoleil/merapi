import java.util.*; import java.util.function.*; import java.util.stream.*;
class Beside {
  static <T> List<T> one(T t) { return null; }
  static <T, R> List<R> map(List<T> l, Function<? super T, ? extends R> g) { return null; }
  static <T> List<T> same(List<T> t) { return t; }
  static <T> T call(List<T> l, Supplier<T> s) { return null; }
  void a() { List<Integer> r = map(new ArrayList<>(one("s")), x -> x); }
  void b() { List<Integer> r = map(new ArrayList<>(List.of("s")), x -> x.trim()); }
  void c() { List<Integer> r = map(new ArrayList<>(Arrays.asList("s", "t")), String::trim); }
  void d() { List<Integer> r = map(same(one("s")), x -> x); }
  void e() { List<String> r = map(new ArrayList<>(List.of("s")), x -> x.foo()); }
  void f() { List<Integer> r = map(new ArrayList<>(new HashSet<>(List.of("s"))), x -> x); }
  void g() { Integer r = call(new ArrayList<>(List.of("s")), () -> 1); }
  void i(List<String> l) { List<Integer> r = map(new ArrayList<>(l), x -> x); }
  void j() { Map<String, Integer> r = map(new ArrayList<>(List.of("s")), x -> x).stream().collect(Collectors.toMap(x -> x, x -> x)); }
}
