import java.util.function.Consumer;
class A {
	void u() { }
	void m(int i, boolean b) {
		switch (i) {
			case 0 -> i * 2;
			case 1 -> 3;
			case 2 -> (u());
			case 3 -> u();
			case 4 -> { }
			default -> i;
		}
		Runnable r = () -> (u());
		Runnable s = () -> b ? u() : u();
		Runnable t = () -> b ? u() : b ? u() : (u());
		Runnable v = () -> 5;
		Runnable w = () -> b ? 1 : 2;
		Consumer<String> c = x -> (x.length());
	}
}
