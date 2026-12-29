import java.util.*; import java.util.function.*;
public class NestedCallCasts { static class P<K, V> { <T extends V> P(K k, T v) { } P(V v, int i) { } static <T extends V, V> P<V,V> ofa(int i, T... v) { return null; } static <T extends V, V> P<V,V> ar(T[] v, T w) { return null; } static <T extends V, V> P<V,V> prim(T v, V w) { return null; } <T extends V, W> P<W,W> mem(T v, W w) { return null; } <T extends W, W> P<W,V> mem2(T v) { return null; } static <T extends V, V> P<V,V> num(T v, T w) { return null; } }
 static class D<V, T extends V> implements Supplier<V> { D(T t) { } public V get() { return null; } } static <T extends V, V> V bare(T t) { return null; }
 static <T extends V, V extends CharSequence> P<V,V> bd(T v) { return null; } static <T extends V, V extends Number & Comparable<V>> P<V,V> bi(T v) { return null; }
 Map<String,String> map; Map<String,Integer> mi; Map<String,String[]> ma; <T> T id(T t) { return t; } static <R> R sup(Supplier<R> s) { return null; }
 void a0() { id(P.ofa(1, map.get(""), "x", map.get(""))); } void a1() { sup(() -> P.ofa(1, map.get(""), "x")); } void a2() { id(P.ofa(1, ma.get(""))); }
 void a3() { id(P.ar(ma.get(""), map.get(""))); } void a4() { id(P.prim(1, mi.get(""))); } void a5() { P<String,String> p = null; id(p.mem(map.get(""), map.get(""))); id(p.mem2(map.get(""))); }
 void a6() { id(new P<>(map.get(""), map.get(""))); id(new P<String,String>(map.get(""), map.get(""))); } void a7() { id(new D<>(map.get(""))); sup(() -> new D<>(map.get(""))); }
 void a8() { id(bare(map.get(""))); String s = sup(() -> bare(map.get(""))); } void a9() { id(bd(map.get(""))); sup(() -> bi(mi.get(""))); }
 void b0() { boolean z = true; sup(() -> P.prim(z ? map.get("") : "", map.get(""))); sup(() -> P.prim((map.get("")), switch (1) { default -> map.get(""); })); }
 void b1() { id(P.num(1, mi.get(""))); id(new D<>(map.get("")) { }); long l = 1; id(P.num(mi.get(""), l)); }
 void b2() { Stream1.of(map.get("")).map(x -> P.prim(x, map.get(x))).map(p -> P.prim(p, p)); } interface Stream1<T> { static <T> Stream1<T> of(T t) { return null; } <R> Stream1<R> map(Function<? super T, ? extends R> f); }
 void b3() { id(id(P.prim(id(map.get("")), map.get("")))); Comparator<Map.Entry<String,String>> c = Comparator.comparing(e -> P.prim(map.get(""), map.get("")).toString()); }
 public static void main(String[] a) { } }
