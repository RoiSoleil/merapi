import java.util.concurrent.*;
class S<A> { StructuredTaskScope<String, Void, Exception>[] a; java.util.List<StructuredTaskScope<String, Void, Exception>[]> b; java.util.concurrent.StructuredTaskScope<?, ?, ?>[] c; StructuredTaskScope.Subtask[] d; StructuredTaskScope<?, ?, ?> e;
  <T extends StructuredTaskScope.Subtask<String> & java.util.concurrent.StructuredTaskScope<String, T, Exception>> void m(StructuredTaskScope.Subtask... x) { Object o = new StructuredTaskScope.Subtask[3]; o = StructuredTaskScope.Subtask[].class; o = (StructuredTaskScope.Subtask<?>[]) o; o = java.util.concurrent.StructuredTaskScope.Subtask.State.values(); }
  void n(java.util.List<? extends StructuredTaskScope.Subtask<?>> l) { for (StructuredTaskScope.Subtask<?> s : l) { switch (s.state()) { case UNAVAILABLE: default: } var st = StructuredTaskScope.Subtask.State.FAILED; } var z = l.get(0); S.<StructuredTaskScope.Subtask<?>>q(); }
  static <Q> void q() { } StructuredTaskScope r[]; StructuredTaskScope.Subtask r2[];
}
@SuppressWarnings("preview") class V { StructuredTaskScope.Subtask<?> u; }
