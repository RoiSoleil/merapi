class C {
	{
		super();
	}
	void a(int[] a) {
		record D() {
			int b() { return a.length + a[0]; }
		}
	}
	int[] a;
	C b;
	static int c() { return a.length + b.b.a.length; }
}
