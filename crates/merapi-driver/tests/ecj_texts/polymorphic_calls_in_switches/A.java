import java.lang.invoke.MethodHandle;
class A {
	Object a(MethodHandle h) throws Throwable {
		return switch (0) {
			case 0 -> h.invoke("a");
			default -> null;
		};
	}
	void b(MethodHandle h, int i) throws Throwable {
		switch (i) {
			case 0 -> h.invoke("a");
			default -> { }
		}
	}
}
