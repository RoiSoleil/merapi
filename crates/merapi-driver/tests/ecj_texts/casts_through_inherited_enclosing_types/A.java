class O<A> { class I<B> { class D { } } class J<B> extends I<B> { } class JJ extends I<A> { } }
class OS<K> { class P<E> { class Q<T> { } } class PS<E> extends P<E> { } }
class EL<U> { class I<V> { class W<Y> { } class W2<Y> extends W<Y> { } } class OI<V> extends I<V> { } }
class A<T, U extends Number> {
  Object a(O<String>.I<?>.D v) { return (O<String>.J<?>.D) v; }
  Object b(O<String>.J<?>.D v) { return (O<String>.I<?>.D) v; }
  boolean c(O<String>.I<?>.D v, O<String>.J<?>.D w) { return v == w; }
  Object d(O<Integer>.I<?>.D v) { return (O<String>.J<?>.D) v; }
  Object e(OS<? super T>.P<T>.Q<T> v) { return (OS<? super T>.PS<T>.Q<T>) v; }
  Object f(OS<T>.P<?>.Q<T> v) { return (OS<? super T>.PS<?>.Q<T>) v; }
  boolean g(EL<? super T>.I<? super T> v, EL<? super T>.OI<? extends Number> w) { return v == w; }
  Object h(EL<String>.I<?>.W<?> v) { return (EL<String>.OI<?>.W2<?>) v; }
  Object i(O<String>.I<?>.D v) { return (O<String>.JJ.D) v; }
  Object j(Object v) { return (O<String>.J<?>.D) v; }
  boolean k(O<T>.J<T>.D v) { return v instanceof O<T>.I<T>.D d; }
}
