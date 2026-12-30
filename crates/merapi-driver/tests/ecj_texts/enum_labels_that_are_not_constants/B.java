enum E {
	A, B, C;
	final E f;
	E() { f = null; }
	void s(E e) {
		switch (e) { case E.f: break; case B: break; }
	}
	int t(E e) {
		return switch (e) { case E.f -> 1; case B -> 2; case C -> 3; };
	}
}
