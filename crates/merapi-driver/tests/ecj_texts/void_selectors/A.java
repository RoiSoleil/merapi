class A {
	static void a() { }
	void b() {
		switch (a()) { default: }
		switch (a()) { case null -> { } }
	}
	int c() { return switch (a()) { default -> 1; }; }
}
