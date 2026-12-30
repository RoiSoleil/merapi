class A {
	void a(Object o, Object p) {
		if (o instanceof String s && p instanceof String s) { }
		if (o instanceof String s || p instanceof String s) { s.length(); }
		if (!(o instanceof String s) && !(p instanceof String s)) { }
		boolean b = o instanceof String s ? p instanceof String s : false;
		b = o instanceof String s ? true : !(p instanceof String s);
		b = b ? o instanceof String s : p instanceof String s;
	}
	void b(Object o) {
		if (!(o instanceof String s)) return;
		String s = "";
		Runnable r = () -> { String s = null; };
	}
	void c(Object o) {
		if (o instanceof final String s) s = null;
	}
	int d(Object o) {
		return switch (o) {
			case String s when o instanceof String s -> 1;
			case R(int i, int i) -> 2;
			default -> 3;
		};
	}
	record R(int a, int b) { }
}
