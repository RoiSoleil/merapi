import java.util.List;
class O<A> { class I<B> { class D<C> { } } class JS extends I<String> { } }
class OI<A> extends O<A>.I<A> { OI(O<A> o) { o.super(); } }
class OE<A> extends O<List<A>> { }
class A<T> {
  Object l(OI<? extends Number> v) { return (O<List<String>>.I<?>) v; }
  Object m(O<List<String>>.I<?> v) { return (OI<? extends Number>) v; }
  boolean n(OE<? super T>.I<? super T> v, OI<? extends Number> w) { return v == w; }
  boolean o(OE<? super T>.I<? super T> v, OI<? extends Number> w) { return w == v; }
  Object p(OI<Integer> v) { return (O<List<String>>.I<?>) v; }
  Object q(O<Runnable>.I<String>.D<? extends List<?>> v) { return (O<? extends Number>.JS.D<? extends T>) v; }
  Object r(O<Runnable>.I<String>.D<? extends List<?>> v) { return (O<? extends Number>.I<String>.D<? extends T>) v; }
  Object s(O<Runnable>.I<String>.D<List<?>> v) { return (O<? extends Number>.I<String>.D<? extends T>) v; }
}
