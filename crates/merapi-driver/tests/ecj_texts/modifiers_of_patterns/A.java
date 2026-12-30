class A {
	record P(int a, int b) { }
	void a(Object o) {
		if (o instanceof public String) { }
		if (o instanceof final String) { }
		if (o instanceof public String s) { }
		if (o instanceof static P(int a, final int b)) { }
		if (o instanceof P(public int a, final int b)) { }
		if (o instanceof P[](int a, int b)) { }
		if (o instanceof String(int a)) { }
		switch (o) {
			case public P(int a, int b): break;
			case public Object p: break;
		}
	}
}
