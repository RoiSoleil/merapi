import java.util.*;
import java.util.function.*;
import java.util.stream.*;
class D<X> { X x;
D() { }
D(X x) { } <Y> D(X x, Y y) { } }
class L {
static <X> X id(X x) { return x; }
static <X> D<X> d(X x) { return null; }
static <X> D<X> d2(X x, X y) { return null; }
static <X, Y> D<Y> dy(X x, Y y) { return null; }
static <X> void v(X x) { }
static <X> D<X> cl(Class<X> c, Object o) { return null; }
static <X> D<X> free(Object o) { return null; }
static <X extends CharSequence> D<X> bd(X x) { return null; }
static <X> D<X> col(Collection<? extends X> c) { return null; }
static <X> List<X> li(List<X> c) { return c; }
@SafeVarargs static <X> D<X> va(X... x) { return null; }
static <X> D<X> it(Iterable<X> c, X x) { return null; }
static <X> X fn(Function<X, X> f, X x) { return x; }
static <X extends Comparable<X>> X max(X a, X b) { return a; }
 static void o(Object o) { }
static void o(String s) { }
static void p(Object o) { }
static void p2(Object o, String s) { }
static void vs(Object... o) { }
static void n(long l) { }
static void n(int i) { }
static void nn(Number n) { }
static <X> void ov(X x) { }
static void ov(CharSequence c) { }
<X> D<X> i(X x) { return null; }
void take(D<Object> d) { }
static void ds(D<String> d) { }
static void dobj(D<Object> d) { }
static <X> void dg(D<X> d) { }
static void dw(D<? extends CharSequence> d) { } }
class A {
<K> void m0(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.dy(null, (Comparable<String>) s);
}
<K> void m1(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
Collections.singleton((Integer) n);
}
<K> void m2(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
Object z = L.d((Object) ls);
}
<K> void m3(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
var z = L.d((List) o);
}
<K> void m4(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
D<String> z = L.free((List<String>) raw);
}
<K> void m5(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
new D<>((Collection<String>) o, s);
}
<K> void m6(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.it(ls, (String) q);
}
<K> void m7(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.p(L.id((Object) g));
}
<K> void m8(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
D<? extends Object> z = L.d((Object) n);
}
<K> void m9(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.v((Object) i);
}
<K> void m10(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
var z = L.d((List<String>) raw);
}
<K> void m11(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.p(L.d((Collection<String>) al));
}
<K> void m12(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.dy((Integer) n, s);
}
<K> void m13(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.v((List) ls);
}
<K> void m14(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
D<? extends Object> z = L.col((List) al);
}
<K> void m15(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.d2(s, (Object) n);
}
<K> void m16(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
D<? extends Object> z = L.d((Comparable<String>) o);
}
<K> void m18(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.d2(null, (Collection<String>) al);
}
<K> void m19(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
D<Object> z = L.d((Number) i);
}
<K> void m20(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
D<String> z = L.free((Integer) o);
}
<K> void m21(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.dy((List) cs, s);
}
<K> void m22(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.v((CharSequence) o);
}
<K> void m23(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.dy(s, (String[]) ao);
}
<K> void m24(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
new D<>((Object) raw);
}
<K> void m25(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.dobj(new D<>((Number) i));
}
<K> void m26(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
new D<>((Integer) k);
}
<K> void m27(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.dobj(new D<>((Object) i));
}
<K> void m28(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
var z = new D<>((Number) i);
}
<K> void m29(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
Supplier<Object> z = () -> (List<String>) o;
}
<K> void m30(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
Supplier<Object> z = () -> (Comparable<String>) q;
}
<K> void m31(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.p(new D<>((CharSequence) s));
}
<K> void m32(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
Object z = new D<>((List<String>) al);
}
<K> void m33(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.p(new D<>((List<String>) raw));
}
<K> void m35(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
cs.contains((String[]) o);
}
<K> void m36(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.d2(o, (Number) k);
}
<K> void m37(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.d2((Object) ls, o);
}
<K> void m38(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
o = (K) g;
}
<K> void m40(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.cl(String.class, (Number) o);
}
<K> void m42(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.dobj(L.free((Number) i));
}
<K> void m44(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
D<Object> z = new D<>((Integer) o);
}
<K> void m45(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
var z = L.free((CharSequence) s);
}
<K> void m46(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
l.take(L.d((Integer) o));
}
<K> void m47(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
raw.add((List<String>) ls);
}
<K> void m48(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
Optional.of((Integer) k).get();
}
<K> void m49(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
D<Object> z = new D<>((Object) ls);
}
<K> void m50(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
Object z = (K) o;
}
<K> void m51(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
Objects.equals((Collection<String>) cs, s);
}
<K> void m52(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
Optional.of((K) g).get();
}
<K> void m53(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
L.dg(new D<>((Integer) i));
}
<K> void m54(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
new D<Object>((Object) o);
}
<K> void m55(Object o, String s, Integer i, List<String> ls, List raw, List<?> lw, ArrayList<String> al, Collection<String> cs, CharSequence q, Number n, int k, K g, String[] as, Object[] ao, D<String> ds, Map<String, Integer> m, L l) throws Exception {
new D<Object>((Integer) i);
}
}
