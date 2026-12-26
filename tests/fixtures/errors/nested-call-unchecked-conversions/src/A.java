import java.util.*; import java.util.function.*; import java.util.stream.*;
class A { static class Raw<T> { T t; Raw(T t) { this.t = t; } T get() { return t; } static <Z> Raw<Z> of(Z z) { return new Raw<>(z); } }
 static class P<A, B> { B b() { return null; } }
 static <E, L extends Collection<E>> P<E, L> pair(Supplier<L> s) { return null; }
 static <E, L extends Collection<E>> E first(L s) { return null; }
 static <E, L extends Collection<E>> Collector<E, ?, L> to(Supplier<L> s) { return null; }
 static <T> List<T> cp(Collection<? extends T> c) { return null; } static <T> T id(T t) { return t; } static <T> T pick(T a, T b) { return b; } static <T> T sup(Supplier<T> s) { return null; }
 static <T> List<T> list(T t) { return null; }
 static <T, R> R apply(Function<T, R> f, T t) { return null; } static <T> List<T> copy(List<T> l) { return l; }
 static class N<E, L extends Collection<E>> { N(L l) { } }
 static List raw() { return null; }
 void m(boolean b, Set r, Supplier<Set> s, Stream<String> st) {
  Raw.of(cp(b ? raw() : raw())).get().size();
  Raw.of(cp(b ? raw() : raw())).zz();
  Raw.of(cp(switch (1) { case 1 -> raw(); default -> raw(); })).zz();
  id(pair(() -> r)).zz();
  Optional.of(pair(() -> r)).zz();
  Optional.of(b ? pair(() -> r) : null).zz();
  pair(() -> r).zz();
  id(pair(s)).zz();
  Optional.of(pair(s)).zz();
  id(pair(() -> r)).b().zz();
  list(first(apply(A::copy, raw()))).zz();
  list(first(raw())).zz();
  new N<>(apply(A::copy, raw())).zz();
  new N<>(id(raw())).zz();
  list(pair(() -> r)).zz();
  Optional.of(st.collect(to(A::raw))).zz();
  Optional.of(st.collect(to(() -> raw()))).zz();
  Optional.of(id(st.collect(to(A::raw)))).zz();
  Optional.of(apply(x -> raw(), 1)).zz();
  Optional.of(apply(x -> cp(raw()), 1)).zz();
  Optional.of(apply((Integer x) -> cp(raw()), 1)).zz();
  sup(() -> cp(b ? raw() : raw())).zz();
  sup(() -> id(first(raw()))).zz();
  List<String> q = id(cp(b ? raw() : raw()));
  List<String> t = cp(cp(raw()));
  Optional.of(new Raw<>(cp(raw()))).zz();
  Optional.of(new N<>(raw())).zz();
  Optional.of(new N<>(b ? raw() : raw())).zz();
  Raw.of(cp(b ? raw() : List.of(""))).zz();
 }
}
