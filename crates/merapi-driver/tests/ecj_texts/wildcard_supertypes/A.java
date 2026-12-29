import java.util.*; import java.util.function.*; import java.util.concurrent.atomic.*;
class A {
	public static <T> List<T> r1(Class<? extends T> clazz) { return null; }
	public static <T> List<T> r2(Class<T> clazz) { return null; }
	public static <T> List<T> r3(T clazz) { return null; }
	public static <T> List<T> r4(List<? extends T> clazz) { return null; }
	void m(AtomicReference a, List<AtomicReference> la) {
		List<AtomicReference<?>> l = r1(AtomicReference.class);
		List<AtomicReference<?>> l2 = r2(AtomicReference.class);
		List<AtomicReference<?>> l3 = r3(a);
		List<AtomicReference<?>> l4 = r4(la);
		List<AtomicReference<String>> l5 = r1(AtomicReference.class);
		List<AtomicReference<String>> l6 = r3(a);
	}
	class Cr<V> implements Comparable<Cr<V>> { public int compareTo(Cr<V> o) { return 0; } }
	static class Cs<V> implements Comparable<Cs<V>> { public int compareTo(Cs<V> o) { return 0; } }
	static <T extends Iterable<T>> void eval(T x) {}
	interface Foo<S, T> extends Iterable<Foo<S,T>> {}
	static <T extends Comparable<T>> void cmp(List<T> x) {}
	static <T extends Comparable<T>> void cmp1(T x) {}
	void n(List<Cr<?>> l, List<Cs<?>> s, Foo<?,?> foo, Cr<?> c) {
	    Collections.sort(l); Collections.sort(s); cmp(l); cmp(s); cmp1(c);
	    eval(foo); A.<Foo<?,?>>eval(foo); A3.<Cr<?>>cmp1(c); A3.<Cr<?>>cmp(l);
	}
}
