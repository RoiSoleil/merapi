interface I {
	void foo();
}
public class X {
	private void foo() {
		class Y {}
		X x = new X() {
			private void foo() {
				class Y {};
			}
		};
		I i = () -> {
			class LX {
				void foo() {
					class Y {};
				}
			};
		};
	}
}
