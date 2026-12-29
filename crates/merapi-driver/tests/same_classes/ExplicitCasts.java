import java.io.Serializable; import java.util.*; import java.util.function.*;
public class ExplicitCasts {
 interface E1 { } interface D1 { void test(); } interface F1<A, B> extends Function<A, B>, Serializable { }
 void a0() { D1 f = (E1 & D1) () -> System.out.println(); f.test(); } void a1() { take((Serializable & UnaryOperator<String>) t -> "x" + t); }  <T> void take(UnaryOperator<T> t) { }
 void a2() { Function<Object,String> f = (Function<Object,String> & Serializable) Object::toString; F1<Object,String> g = (F1<Object,String> & E2) Object::toString; } interface E2 { }
 static class M<T> { Integer fromInt(int i) { return i; } int toInt(T t) { return 1; } T from(int i) { return null; } }
 <T> void a3() { M<T> m = new M<>(); wr((F1<Integer, T> & Serializable) m::from, (F1<T, Integer> & Serializable) m::toInt); } static <T> void wr(F1<Integer, T> a, F1<T, Integer> b) { }
 void a4(List<Number> l) { float x = (float) l.get(0); byte b = (byte) l.get(0); double d = (double) l.get(1); } <T> T doTest(T t) { return t; }
 void a5(List<? extends Number> l, List<Comparable<Integer>> c, List<Object> o, List<Serializable> s) { float x = (float) l.get(0); int i = (int) c.get(0); int j = (int) o.get(0); int k = (int) s.get(0); }
 void a6() { byte b = 1; byte r = (byte) doTest((Number) b); List<? super Integer> q = null; int z = (int) q.get(0); int w = (Integer) q.get(0); }
 interface Doc { String n(); } interface HasId extends Doc { String id(); } interface HasName extends Doc { default String name() { return ""; } } interface HasMain extends Doc { Class<?> main(); }
 <X extends Doc & HasMain & HasName> void b0(X x) { x.name(); x.main(); x.n(); HasName h = x; HasMain m = x; acc(x); acn(x); } void acc(HasMain m) { } void acn(HasName m) { }
 <X extends Doc & HasMain> Optional<X> b1(Object o) { X x = (X) o; Document2 d = null; X y = (X) d; return Optional.of(x); } interface Document2 { }
 interface Bg<T> { T inBackground(Object o); } interface Wt<T> { T usingWatcher(Object o); } interface Bp<T> extends Bg<T> { T forPath(); }
 <T, P extends Wt<Bp<T>> & Bg<T>> T b2(P p, boolean z) { return z ? p.inBackground(this) : p.usingWatcher(this).inBackground(this); }
 interface Sync<B extends Sync<B, C>, C> { B http(Object o); } interface Aws<B extends Aws<B, C>, C> { B region(Object o); B cred(Object o); } interface Ends<B> { B endpoint(Object o); }
 <B extends Aws<B, C> & Sync<B, C>, C> C b3(B b) { b.region(1).http(2).cred(3); return null; } <B extends Ends<B> & Sync<B, C>, C> B b4(B b) { return b.endpoint(1).http(2).endpoint(3); }
 interface Msk { int mask(); } interface Fs<F extends Msk> extends Iterable<F> { int getMask(); }
 <T extends Enum<T> & Msk, F extends Fs<T> & E2> void b5(F f, T t, List<T> ts, List<F> fs) { f.getMask(); fs.get(0).getMask(); ts.get(0).mask(); for (T q : ts) q.mask(); mk(t); mk(ts.get(0)); for (Msk q : ts) q.mask(); } static void mk(Msk m) { }
 interface Prov { } interface Http extends Prov { interface B<P extends Http, Q extends B<P, Q>> { P build(); Q en(boolean b); } } static final class Cont implements Http { static Bu builder() { return null; } static class Bu implements Http.B<Cont, Bu> { public Cont build() { return null; } public Bu en(boolean b) { return this; } } }
 Prov p; void b6() { p = Cont.builder().en(true).build(); p = Cont.builder().build(); Prov[] a = { Cont.builder().build() }; pv(Cont.builder().build(), Cont.builder().en(false).build()); } void pv(Prov... p) { }
 interface Fi<T, R> extends Serializable { R ap(T t); } interface Bl<T> { <R> Bl<T> with(Fi<? super T, ? extends R> f, R r); <R extends Comparable<?> & Serializable> Bl<T> wi(Fi<? super T, R> f, R r); T build(); } static <T> Bl<T> fo(Class<T> c) { return null; }
 void b7() { fo(String.class).with(String::length, 8080).with(String::trim, "a").build(); fo(String.class).wi(String::length, 1); Fi<String, Integer> z = String::length; cv(String::length); } static <A> void cv(Fi<String, A> f) { }
 void c1(Object o, D1 d, Supplier<Object> s) { D1 x = (E1 & D1) o; Object y = (E1 & D1) o; Object z = (E1 & D1) () -> { }; E1 w = (E1 & D1) () -> { }; D1 v = (E1 & D1) (D1) o; D1 u = (E1 & D1) d; D1 t = (E1 & D1) s.get(); D1 q = (E1 & D1) (s.get()); E2 r = (E1 & D1 & E2) (o); E1 p = (E1 & D1 & E2) o; ((E1 & D1) o).test(); var m = (E1 & D1) o; m.test(); }
 <N extends Number, S extends Serializable & Comparable<S>> void c2(N n, S s, List<N> l, List<S> k, Object[] a, Number f) { int i = (int) (Object) n; i = (int) (Object) s; i = (int) a[0]; float g = (float) f; g += (float) f; g = (float) (f); g = (float) (Number) a[1]; g = true ? (float) f : 1; }
 public static void main(String[] a) { }
}
