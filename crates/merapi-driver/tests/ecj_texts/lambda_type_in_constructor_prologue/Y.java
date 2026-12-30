import java.util.function.Supplier;
class E {
	E(Supplier<Object> factory) { }
}
public class Y extends E {
	Y() {
		super( () -> {
			class Z extends E {
				Z() {
					super(() -> new Object());
				}
			}
			return new Z();
			});
	}
	public static void main(String[] args) {
		new Y();
	}
}
