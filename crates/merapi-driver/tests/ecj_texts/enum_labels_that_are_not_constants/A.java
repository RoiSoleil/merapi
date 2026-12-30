enum A {
	B, C;
	static final A E = null;
	static final int F = 1;
	void a(A a) {
		switch (a) { case E: case C: }
		switch (a) { case C: case A.E: }
		switch (a) { case E: case B: }
		switch (a) { case A.F: }
		switch (a) { case A.G: }
	}
	int b(A a) {
		return switch (a) { case E -> 1; case B -> 2; };
	}
}
