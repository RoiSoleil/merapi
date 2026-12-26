import java.util.concurrent.*;
abstract class Q implements StructuredTaskScope<String, Void, Exception> {
  java.util.function.Supplier<Object> s = StructuredTaskScope::open;
  StructuredTaskScope[] a; java.util.concurrent.StructuredTaskScope.Subtask<String>[] b;
  boolean t(Object o) { return o instanceof StructuredTaskScope.Subtask<?> q && q.state() == StructuredTaskScope.Subtask.State.SUCCESS; }
  Object c(Object o) { return (StructuredTaskScope<?, ?, ?>) o; }
  @SuppressWarnings("preview") StructuredTaskScope.Subtask<String> ok;
  java.util.function.Function<Integer, java.util.List<Integer>> f = null;
  java.util.List<String> l = java.util.List.ofLazy(3, i -> "" + i);
  java.util.Map<String, String> m = java.util.Map.<String, String>ofLazy(java.util.Set.of("a"), i -> i);
  /** {@link StructuredTaskScope} */ void d() { StructuredTaskScope.Joiner.awaitAll(); }
}
