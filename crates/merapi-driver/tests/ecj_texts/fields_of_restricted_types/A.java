class A {
	record a;
	Object b() { return a; }
	void c() { a = null; this.a = null; }
}
