import java.util.*; import java.util.function.*; import java.util.stream.*;
class B {
 static <E, L extends Collection<E>> Collector<E, ?, L> to(Supplier<L> s) { return null; }
 static <E, L extends Collection<E>> Collector<E, Object, L> to2(Supplier<L> s) { return null; }
 static <T, A, R> R col(Collector<? super T, A, R> c) { return null; }
 static <A, R> R col2(Collector<String, A, R> c) { return null; }
 static <T> T id(T t) { return t; } static <T> List<T> list(T t) { return null; }
 static List raw() { return null; } static Collector rc() { return null; }
 static <T> List<T> cp(Collection<? extends T> c) { return null; } static <T> List<T> cp2(Collection<T> c) { return null; }
 void m(boolean b, Stream<String> st) {
  st.collect(to(B::raw)).zz();
  id(st.collect(to(B::raw))).zz();
  list(st.collect(to(B::raw))).zz();
  list(col(to(B::raw))).zz();
  list(col2(to(B::raw))).zz();
  list(col2(to2(B::raw))).zz();
  list(col2(rc())).zz();
  list(col2(id(rc()))).zz();
  list(st.collect(to(ArrayList::new))).zz();
  cp(b ? raw() : List.of("")).zz();
  cp(b ? raw() : raw()).zz();
  cp2(b ? raw() : raw()).zz();
  cp2(b ? raw() : List.of("")).zz();
 }
}
