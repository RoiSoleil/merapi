enum E {
	public A, @Deprecated static B { }, C;
	void m() { Missing a; }
}
@interface I extends Object {
	int a();
	I() { }
	c();
	@Deprecated d();
}
@interface J implements Runnable { int f(); }
record R(int a) {
	R throws Exception, Error { Missing b; }
}
class C {
	C { Missing c; }
	void m(int a, C this) { }
	void n(C this, int b, C C.this) { }
	void o() {
		java.util.function.Function<String, String> f = (final x) -> x;
		java.util.function.Function<String, String> g = (String this) -> null;
		int[][] h = new int[][3], i = new int[2][][4];
		Missing d;
	}
}
class D<X> extends X { }
class G<X> { class H implements X { } }
