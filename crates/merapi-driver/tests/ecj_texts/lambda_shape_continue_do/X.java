interface I {
	String apply(int x);
}
public class X {
	void goo(I i) {}
	void t() {
		goo((x) -> { do { continue; } while (false); });
		goo((y) -> { switch (y) { default: throw new RuntimeException(); } });
	}
}
