import java.util.*;
class Creations {
	void one(List<String> l) { } <Z> void gen(List<Z> l) { } void va(List<String>... l) { } <Z> void half(List<String> l, Z z) { } void two(int i, List<String> l) { } static void st(List<String> l) { }
	void m(boolean k) {
		one((new ArrayList<String>()));
		this.<String>gen(new ArrayList<String>());
		va(new ArrayList<String>(), new ArrayList<String>());
		half(new ArrayList<String>(), 1);
		two(1, new ArrayList<String>());
		one(k ? new ArrayList<String>() : null);
		one(new ArrayList<String>(new ArrayList<String>()));
		one(new ArrayList<String>(3));
		one(new ArrayList<String>() { });
		Creations.st(new ArrayList<String>());
		new HashMap<String, List<String>>().put("a", new ArrayList<String>());
		((List) null).add(new ArrayList<String>());
		Collections.sort(new ArrayList<String>());
		Collections.emptyList().add(new ArrayList<String>());
		one(new T3<Integer>());
		new C(new ArrayList<String>());
		new C<String>(new ArrayList<String>());
		new C<>(new ArrayList<String>());
		one(switch (1) { default -> new ArrayList<String>(); });
		half(new ArrayList<String>(new ArrayList<String>()), new ArrayList<String>());
		List<String> l = new ArrayList<String>(new HashSet<String>());
		Optional.of(new ArrayList<String>()).get(); new Object().equals(new ArrayList<String>(3));
		throw new RuntimeException(new ArrayList<String>().toString());
	}
	static class T3<X> extends ArrayList<String> { } static class C<X> { C(List<X> l) { } }
	Creations(List<String> l) { } Creations() { this(new ArrayList<String>()); } static class S extends Creations { S() { super(new ArrayList<String>()); } } enum E { P(new ArrayList<String>()); E(List<String> l) { } }
}
