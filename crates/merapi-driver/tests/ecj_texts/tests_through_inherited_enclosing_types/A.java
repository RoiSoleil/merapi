class O<A> { class I<B> { class D { } class G<C> { } } class J<B> extends I<B> { } }
class OS<K> { class P { class Q<T> { } } class PS extends P { } }
class A<T, U extends T> {
  boolean a(O<?>.I<?>.D v) { return v instanceof O<?>.J<?>.D; }
  boolean b(O<String>.I<?>.D v) { return v instanceof O<String>.J<?>.D d; }
  boolean c(O<?>.I<?>.G<?> v) { return v instanceof O<?>.J<?>.G<?>; }
  boolean d(Object v) { return v instanceof O<?>.J<?>.D; }
  boolean e(OS<?>.P.Q<?> v) { return v instanceof OS<?>.PS.Q<?>; }
  boolean f(O<T>.I<T>.D v) { return v instanceof O<U>.J<?>.D; }
}
