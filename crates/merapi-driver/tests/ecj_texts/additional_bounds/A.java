import java.util.*;
class A<A0, B0 extends A0 & java.io.Serializable> {
  interface I<Z> {}
  static class P<Z> {}
  <T, U extends Object & P<? super T>> void a() {}
  <T extends Object & List<T> & String> void b() {}
  <T extends Runnable, U extends Runnable & T> void c() {}
  <C extends Number, D extends C & Comparable<C>> int m(D d) { return d.compareTo(null); }
}
