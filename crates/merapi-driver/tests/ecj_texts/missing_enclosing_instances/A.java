enum A {
	B { void a() { A.this.name(); } };
	void a() { }
	static class C { Object b() { return A.this; } }
	class D { static Object c() { return A.this; } }
}
