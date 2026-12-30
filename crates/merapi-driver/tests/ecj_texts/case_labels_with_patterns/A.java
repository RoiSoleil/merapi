class A {
	void a(Object o) {
		switch (o) {
			case Integer i, String s: break;
			case Integer i, Foo: break;
			case Long l, 1, Short c: break;
			case null, Byte b when b > 1: break;
			case Character c, default: break;
		}
	}
	void b(Object o) {
		switch (o) {
			case String s:
			case Integer i:
				System.out.println();
			case Long l:
				break;
			case default:
			default:
		}
	}
	void c(Object o) {
		switch (o) {
			case String s:
			case Integer i:
				foo();
			default:
		}
	}
	int d(Integer i, int j) {
		switch (j) { case null: default: }
		return switch (i) {
			default -> 1;
			case Integer k -> 2;
		};
	}
	int e(int i) {
		return switch (i) {
			case 1 -> 1;
			default: yield 2;
		};
	}
	void f(String s) {
		switch (s) {
			case "ab":
			case "a" + "b":
			case true ? s : "c":
			default:
		}
	}
	int g(Object o) {
		return switch (o) {
			case String s when 1 == 2 -> 1;
			default -> 2;
		};
	}
}
