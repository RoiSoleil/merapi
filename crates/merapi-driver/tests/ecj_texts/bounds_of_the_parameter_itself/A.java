import java.util.*;
class A<T extends Number, S extends T> {
  A<? extends Long, ? extends S> a; A<Long, ? extends S> b; A<? super Integer, ? extends S> c; A<?, ? extends S> d;
  <Q extends T> void m() { A<? extends Long, ? extends Q> e; A<? extends T, ? extends Q> e2; A<Integer, ? extends Q> e3; }
  <Q extends Number> void n() { A<? extends Long, ? extends Q> e; A<? extends Number, ? extends Q> e2; }
  <Q extends Long> void o() { A<? extends Long, ? extends Q> e; A<? extends Integer, ? extends Q> e2; }
  <Q extends R, R> void p() { A<? extends Long, ? extends Q> e; A<? extends Integer, ? extends R> e2; }
  <Q extends R, R extends Integer> void q() { A<? extends Long, ? extends Q> e; A<? extends Integer, ? extends R> e2;A<? extends Integer, ? extends Q> e3; }
}
class V<T, S extends T> { V<? extends Long, ? extends S> a;  V<? extends List<T>, ? extends S> b; V<? extends List<T>, ? extends T> c; 
  <Q extends T> void m() { V<? extends Long, ? extends Q> e; V<Long, ? extends Q> f;} <Q extends ArrayList<T>> void n() {V<? extends List<T>, ? extends Q> b; V<? extends Set<T>, ? extends Q> c;} }
