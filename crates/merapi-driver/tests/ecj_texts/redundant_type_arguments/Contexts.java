import java.util.*;
import java.util.function.*;
class Contexts {
	void sup(Supplier<List<String>> s) { } <Z> Z gsup(Supplier<Z> s) { return null; } void one(List<String> l) { } <Z> void fun(Function<Z, List<String>> f, Z z) { } void mixed(Supplier<List<String>> s, List<String> l) { }
	List<String> f; List<String>[] af; static final Map<String, String> SF = new HashMap<String, String>();
	void m(boolean k, List<String> p) {
		sup(() -> new ArrayList<String>());
		sup(() -> { return new ArrayList<String>(); });
		sup(() -> { List<String> i = new ArrayList<String>(); one(new ArrayList<String>()); one(new ArrayList<String>(p)); return i; });
		gsup(() -> new ArrayList<String>());
		gsup(() -> { List<String> i = new ArrayList<String>(); one(new ArrayList<String>()); return i; });
		List<String> g = gsup(() -> new ArrayList<String>());
		fun(z -> new ArrayList<String>(), 1);
		mixed(() -> null, new ArrayList<String>());
		mixed(() -> null, new ArrayList<String>(p));
		Supplier<Object> o = () -> { List<String> i = new ArrayList<String>(); one(new ArrayList<String>()); return new ArrayList<String>(); };
		Runnable r = () -> { List<String> i = new ArrayList<String>(p); one(new ArrayList<String>(p)); new ArrayList<String>(p); };
		List[] raw = { new ArrayList<String>(), new ArrayList<String>(p) };
		List<?>[] wild = { new ArrayList<String>(), new ArrayList<Object>() };
		af[0] = new ArrayList<String>(); this.f = new ArrayList<String>(); f = f == null ? new ArrayList<String>() : (new ArrayList<String>());
		(new ArrayList<String>(p)).size(); new ArrayList<String>(p); Object q = new ArrayList<String>(p); var v = new ArrayList<String>(p); for (String s : new ArrayList<String>(p)) { }
		Object c = (Object) new ArrayList<String>(p); boolean b = new ArrayList<String>(p) == null; String s = "" + new ArrayList<String>(p); synchronized (new ArrayList<String>(p)) { } assert new ArrayList<String>(p) != null;
		Object an = new ArrayList<String>(p) { }; one(new ArrayList<String>(p) { }); List<String> an2 = new ArrayList<String>() { void x() { } }; List<String> an3 = new ArrayList<String>() { private void x() { } int fld; public int size() { return 0; } };
		one(k ? new ArrayList<String>(p) : null); one(k ? new ArrayList<String>() : null); List<String> cond = k ? (k ? new ArrayList<String>() : p) : p;
		new Thread(() -> { List<String> i = new ArrayList<String>(); }); Comparator<String> cmp = Comparator.comparing(x -> new ArrayList<String>().size());
		try (AC<String> ac = new AC<String>(); AC<String> ad = new AC<String>("")) { } switch (new ArrayList<String>(p).size()) { default: } throw new Err(new ArrayList<String>());
	}
	static class Err extends RuntimeException { Err(List<String> l) { } } static class AC<X> implements AutoCloseable { AC() { } AC(X x) { } public void close() { } }
	static class Node<K, V> { K k; Node<K, V> n; Node(K k, V v, Node<K, V> n) { this.n = new Node<K, V>(k, v, null); this.n = new Node<K, V>(k, v, n); n = new Node<K, V>(null, null, null); } Node<K, V> nn() { return new Node<K, V>(k, null, this); } }
	class Bd<X extends Number> { Bd(X x) { } Bd() { } } Bd<Integer> b1 = new Bd<Integer>(1); Bd<Number> b2 = new Bd<Number>(1); Bd<? extends Number> b3 = new Bd<Integer>(1); Bd<?> b4 = new Bd<Number>(); Contexts.Bd<Integer> b5 = new Contexts.Bd<Integer>(2); Contexts.Bd<Integer> b6 = this.new Bd<Integer>(2);
}
class Results { List<String> z(int i, List<String> p) { List<String> a = switch (i) { case 1: yield new ArrayList<String>(); case 2: { List<String> q = new ArrayList<String>(); yield (i > 3 ? new ArrayList<String>(p) : q); } default: yield switch (i) { case 4 -> new ArrayList<String>(); default -> new ArrayList<String>(p); }; }; System.out.println(switch (i) { default -> new ArrayList<String>(p); }); return switch (i) { default -> { try { yield new ArrayList<String>(); } finally { } } }; } }
