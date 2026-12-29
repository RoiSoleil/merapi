class B {
	void a(int w) {
		switch (w) {
			case 1 -> {}
			default -> {}
		}
		int z = ;
	}
	void b(int w) {
		int z = ;
		switch (w) {
			case 1 -> {}
			default -> {}
		}
	}
	void c(int w) {
		int y = 0;
		switch (w) {
			case 1, 2: y = ;
		}
	}
	void d(int w) {
		switch (w) {
			case 1, 2 ) ;
		}
	}
	void e(int w) {
		int y = switch (w) { default: break; } ) ;
	}
	void f(int w) {
		switch (w) {
			case 1 -> {}
			case 2 -> { int y = 0x; }
		}
	}
	void g(Object w) {
		if (w instanceof String s) {
			int y = ;
		}
	}
	void h(Object w) {
		int y = ;
		if (w instanceof String s) {
		}
	}
}
