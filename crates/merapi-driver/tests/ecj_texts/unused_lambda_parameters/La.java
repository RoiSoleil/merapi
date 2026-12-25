import java.util.function.*; import java.util.*;
class La { Function<String, String> f = x -> ""; static BiFunction<String, Integer, String> g = (a, b) -> a;
 void m(List<String> l) { l.forEach(s -> { }); l.forEach((String t) -> { int q = 1; }); l.forEach(_ -> { }); l.forEach(u -> { u = "a"; }); l.forEach(v -> { v += "a"; });
  BiFunction<Integer, Integer, Integer> h = (i, j) -> { i++; return 1; }; Function<String, Function<String, String>> n = o -> p -> "k"; Function<String, Function<String, String>> n2 = o -> p -> o; h.apply(1, 2); n.apply(null); n2.apply(null);
  if (false) { l.forEach(d -> { }); } new Thread() { public void run() { l.forEach(w -> { }); } }; }
 @SuppressWarnings("unused") void s(List<String> l) { l.forEach(x -> { }); }
 La() { this(z -> 1); } La(Function<String, Integer> f) { } enum E { A(x -> 2); E(Function<String, Integer> f) { } } void c() { try { } catch (RuntimeException e) { } }
}
