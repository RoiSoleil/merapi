class B { static <Q> int q2(int i) { return i; } static <Q> void q() { } <Q> B() { } void m() { B.<D>q(); this.<D[]>r(); new <D>B(); B.<java.util.List<D>>q(); } <Q> void r() { } }
class C extends B { C() { <D>super(); } Object o = java.util.List.<D>of(); Runnable x = B::<D>q; }
class E { static <Q> Q i(Q q) { return q; } static <T> void acc(java.util.function.Supplier<T> s) { } static <T> void acc(Runnable s) { }
  static <Q> E mk() { return null; } <Q> E() { }
  void m() { i(i(B.<D[]>q2(1))); Runnable r = () -> B.<D>q(); acc(() -> E.<D>mk()); java.util.function.Supplier<E> e = E::<D>new; boolean b = true; Runnable z = b ? B::<D>q : () -> new <D>E(); E y = new <D>E() { }; }
}
