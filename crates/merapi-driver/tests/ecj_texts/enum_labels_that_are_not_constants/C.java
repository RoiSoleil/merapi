enum P {
	A, B, C;
	final P f;
	static final P g = null;
	P() { f = null; }
	int m(P e) {
		switch (e) { case (P.f): break; default: break; }
		return 0;
	}
}
