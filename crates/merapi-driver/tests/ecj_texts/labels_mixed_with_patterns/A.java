class A {
	int a(Object o) {
		return switch (o) {
			case Integer i when i > 1, null -> 1;
			default -> 4;
		};
	}
}
