import java.util.*; import java.util.function.*; import java.util.stream.*;
class Lambdas {
  Map<String, Set<String>> m;
  Set<String> f(String k, Set<String> s) {
    return m.computeIfAbsent(k,
      u -> s.stream()
        .map(x -> x + k)
        .collect(Collectors.toSet()));
  }
  void g() {
    Function<List<String>, Object> a = l -> l.stream()
      .collect(Collectors.toList());
    Function<List<String>, Integer> b = l -> l.stream()
      .toList().size();
    Function<List<String>, String> c = l -> l
      .get(0)
      .trim();
    Function<List<String>, Integer> d = l ->
      l
      .size();
    Function<List<String>, String> e = l -> l
      .get(0);
    Function<List<String>, String> e2 = l -> "a"
      + l;
    Function<List<String>, String> e3 = l -> l == null
      ? "a"
      : l.get(0);
    Function<List<String>, String> e4 = l -> (l
      .get(0));
    Function<List<String>, String> e5 = l -> (String)
      l.get(0);
    Runnable r = () -> m
      .clear();
    Function<List<String>, Object> e6 = l -> new ArrayList<String>(
      l) { };
    Function<List<String>, List<String>> e7 = l -> new
      ArrayList<>(
      l);
  }
}
