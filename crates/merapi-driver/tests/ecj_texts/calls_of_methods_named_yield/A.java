class A {
	void a() { yield(1); }
	void b() { int i; yield(1); }
	void c() { yield(null); }
	void d() { yield(1).foo(); }
	int e = 1 + yield(1);
	int f() { return yield(yield(2)); }
	void g() { this.yield(1); }
	int yield(int i) { return i; }
}
class B {
	void a() { yield(1); foo(); }
	void b() { yield(1)[0] = 2; }
	int c = yield(2);
}
