class A {
	int a(int i) {
		A: while (i == 0) {
			i = switch (i) {
				case 0: {
					for (;;) {
						break A;
					}
					yield 1;
				}
				case 1: continue;
				default: break B;
			};
		}
		return i;
	}
	int b(int i) {
		return switch (i) {
			case 0 -> { i = 1; }
			default -> {
				switch (i) {
					case 0 -> { yield 0; }
				}
			}
			case 1 -> 1;
		};
	}
	int c(int i) {
		return switch (i) {
			case 0: yield 1;
			default: i = 2;
		};
	}
}
