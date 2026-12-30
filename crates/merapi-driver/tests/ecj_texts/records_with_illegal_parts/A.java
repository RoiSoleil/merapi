record A(final int a, int... b, int c) {
	{
		int d;
	}
	A(int d, int[] b, int e) {
		this.a = d;
		this.b = b;
		this.c = e;
	}
	void f(String... a, int b) { }
}
