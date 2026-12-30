class A {
	void a(Object o) {
		switch (o) {
			case String s -> { }
			default -> { }
		}
	}
	void b(Integer i, String s) {
		switch (i) {
			case Integer j when j > 1 -> { }
			default -> { }
		}
		switch (s) {
			case null -> { }
			default -> { }
		}
	}
	int c(Object o) {
		return switch (o) { default -> 1; };
	}
}
