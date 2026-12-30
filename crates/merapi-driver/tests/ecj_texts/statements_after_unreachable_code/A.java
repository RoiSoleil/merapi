class A {
	int a(int i) {
		switch (i) {
			case 1: return 1;
				break;
			default: return 2;
				break;
		}
	}
	int b() {
		while (true) {
			return 1;
			break;
		}
	}
	int c() {
		return 1;
		int x;
		x++;
	}
	void d() {
		for (;;) { }
		for (;;) { }
		a(1);
	}
	void e(int i) {
		while (false);
		while (false) i = 1;
		for (; false; ) { i = 2; }
		for (;;) { break; }
	}
}
