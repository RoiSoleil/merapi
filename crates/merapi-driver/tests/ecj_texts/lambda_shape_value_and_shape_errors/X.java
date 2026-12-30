interface I {
	String foo(int x);
}
interface J {
	String bar();
}
public class X {
	void goo(I i) {}
	void gooJ(J j) {}
	void t1() {
		J assigned = () -> {
			System.out.println();
		};
	}
	void t2() {
		final boolean FALSE = false;
		goo((x) -> {
			if (FALSE) return "";
		});
	}
	void t3() {
		final boolean FALSE = false;
		goo((x) -> {
			while (FALSE) throw new RuntimeException();
		});
	}
	void t4() {
		gooJ(() -> {});
	}
}
