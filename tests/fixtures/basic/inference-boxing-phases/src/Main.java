public class Main {
	static <U> Integer box(U u) { return 1; }
	static <T> void sink(int n, T t) {}
	static <U> int unbox(U u) { return 1; }
	static <T> void sinkVar(T t, Integer... ns) {}

	void test() {
		sink(box("s"), "x");
		sinkVar("x", unbox("s"));
	}

	public static void main(String[] args) {
		new Main().test();
	}
}
