import java.util.*;
class A<T> extends A<String> {}
class T3 { interface M<Z> {} static class A<T> {} }
class T4 extends T5<A9<T4>> {} class T5<Q> {} class A9<Q> extends T4 {}
class B { static <E extends Enum<E>> EnumSet<E> all(Class<E> c) { return null; } static <U extends List<U>> U foo() { return null; } static <N extends Number & Comparable<? super N>> void nc(Class<N> c, N n) {}
  void t(Class c, Supplier s) { EnumSet<Enum> e = all(c); String x = (String) foo(); nc(c, null); String y = foo();
   Object o = new ArrayList<Object>() { @Override void n() {} }; o = new ArrayList<>() { @Override public void n(int i) {} public String q() { return null; } }; }
  interface Supplier {} 
}
