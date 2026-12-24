import java.util.*; import java.util.function.*;
class Unnamed { record P(int a, Object b) { } sealed interface S permits X, Y { } record X(int i) implements S { } record Y(String s, int j) implements S { }
 static class R implements AutoCloseable { public void close() { } }
 void l() { Consumer<String> a = _ -> { }; BiFunction<String, Integer, String> b = (_, _) -> "a"; BiFunction<String, Integer, String> c = (x, _) -> x; BiFunction<String, Integer, String> d = (_, y) -> { int z = y; return "" + z; }; IntBinaryOperator e = (int _, int _) -> 1; BiFunction<Long, Double, String> f = (var _, var q) -> "" + q; }
 void c() { try { l(); } catch (RuntimeException _) { int k = 1; System.out.println(k); } try { l(); } catch (IllegalStateException | IllegalArgumentException _) { } }
 void f(List<String> l, int[] a) { for (var _ : l) { int q = 2; System.out.println(q); } for (int _ : a) { } for (String _ : l) System.out.println(); for (int i = 0, _ = 1; i < 2; i++) { } }
 void t() throws Exception { try (var _ = new R()) { int z = 1; System.out.println(z); } try (R _ = new R(); R r = new R(); var _ = new R()) { System.out.println(r); } }
 void v() { var _ = 1; int _ = l(3); String _ = "a"; final int _ = 4; long _ = 5L; int z = 1; System.out.println(z); }
 int l(int i) { return i; }
 int p(Object o) { if (o instanceof P(int _, String s)) return s.length(); if (o instanceof P(var _, _)) return 1; if (o instanceof String _) return 2; if (o instanceof Integer _ && o.hashCode() > 1) { int w = 1; return w; } return 0; }
 int s(S s) { return switch (s) { case X(_) -> 1; case Y(var _, int j) when j > 1 -> j; case Y(String _, _) -> 3; }; }
 int u(Object s) { return switch (s) { case X _ -> 1; case Y _, String _ -> 2; case Integer _ when s.hashCode() > 1 -> 4; default -> 3; }; }
 Runnable g() { return () -> { try (var _ = new R()) { for (var _ : List.of(1)) { } int _ = 1; Consumer<String> k = _ -> { int m = 1; System.out.println(m); }; } catch (Exception _) { } }; }
}
