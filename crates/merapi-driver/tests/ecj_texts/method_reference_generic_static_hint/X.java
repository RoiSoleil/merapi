interface I {
	int apply(int x);
}
public class X {
	public static void main(String[] args) {
		X x = new X();
		I i = x::bar;
		i.apply(1);
	}
	<T> int bar(int x) { return x; }
}
