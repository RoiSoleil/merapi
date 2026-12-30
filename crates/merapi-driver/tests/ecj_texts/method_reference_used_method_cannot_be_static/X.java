interface I {
	int foo(int i);
}
public class X {
	public static void main(String[] args) {
		X x = new X();
		I i = x::foo;
		i.foo(3);
	}
	int foo(int x) {
		return x;
	}
}
