class A {
	void a() { yield 1; }
	void b() { yield y; }
	void c() { yield y = null; }
	void d() { int i; yield 1; }
	void e() { { yield 1; } }
	void f() { new yield(); }
	void g() { yield[] y; }
	Runnable r = () -> { yield 1; };
	static { yield 1; }
}
class yield { }
