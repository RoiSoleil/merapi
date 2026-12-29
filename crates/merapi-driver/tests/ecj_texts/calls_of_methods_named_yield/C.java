class C {
	Object a = new Object() { void run() { yield 1; } };
	Object b = new Object() { { yield(1); } };
	Object c = new Object() { class D { void run() { yield 1; } } D d = new D(); };
}
enum E {
	F { void run() { yield(1); } };
	void run() { yield(1); }
}
