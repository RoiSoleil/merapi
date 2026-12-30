public class T2 {
	public static void run(I i) {}
	public interface I {
		P<String> m(P<Integer> p);
	}
	private interface P<T> {}
}
