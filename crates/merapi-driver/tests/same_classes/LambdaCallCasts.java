import java.util.*; import java.util.function.*;
public class LambdaCallCasts { record P<K, V>(K k, V v) { static <T extends V, V> P<V,V> of2(T v) { return null; } static <T extends V, V> P<V,V> ofa(T... v) { return null; } static <T extends V, V> P<V,V> two(T v, T u, V w) { return null; } static <V, T extends V> P<V,V> sw(T v) { return null; } static <T extends V, V> P<V,V> li(T v, List<T> l) { return null; } static <T extends V, V, U> P<V,U> un(T v, U u) { return null; }  static <T extends Comparable<T>, V> P<V,V> cm(T v, V w) { return null; } }
 Map<String,String> map; <T> T id(T t) { return t; } <T> void take(T t) { } static <A, R> R ap(Function<A, R> f) { return null; } static <R> R sup(Supplier<R> s) { return null; }
 void a0() { id(P.of2(map.get(""))); }
 void a1() { take(P.of2(map.get(""))); }
 void a2() { sup(() -> P.of2(map.get(""))); }
 void a3() { sup(() -> P.ofa(map.get(""))); }
 void a4() { sup(() -> P.two(map.get(""),map.get(""),map.get(""))); }
 void a5() { sup(() -> P.sw(map.get(""))); }
 void a6() { sup(() -> P.li(map.get(""),null)); }
 void a7() { sup(() -> P.un(map.get(""),map.get(""))); }
 void a8() { sup(() -> P.cm(map.get(""),map.get(""))); }
 void a9() { Supplier<P<String,String>> z = sup(() -> () -> P.of2(map.get(""))); }
 void b0() { sup(() -> id(map.get(""))); }
 void b1() { sup(() -> { Object o = P.of2(map.get("")); return P.of2(map.get("")); }); }
 void b2() { sup(() -> true ? P.of2(map.get("")) : null); }
 void b3() { sup(() -> P.two(map.get(""), "a", "b")); }
 void b4() { sup(() -> P.two(map.get(""), "a", 1)); }
 void b5() { P<String,String> p = sup(() -> P.two(map.get(""), "a", "b")); }
 void b6() { P<String,String> p = sup(() -> P.of2(map.get(""))); }
 void b7() { id(P.of2(id(map.get("")))); }
 void b8() { sup(() -> P.two("a", map.get(""), "b")); }
 void b9() { sup(() -> Optional.of(map.get("")).orElse(map.get(""))); }
 void c0() { sup(() -> Map.of(map.get(""), map.get(""))); }
 public static void main(String[] a) { } }
