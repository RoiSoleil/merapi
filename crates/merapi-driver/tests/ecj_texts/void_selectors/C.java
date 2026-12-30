class C {
	void v() { }
	int f() {
		return switch (v()) { case 1 -> 1; default -> 2; };
	}
}
class D {
	void v() { }
	void f() {
		switch (v()) { }
	}
}
class E {
	void v() { }
	void f() {
		switch (v()) { case 1 -> { } default -> { } }
	}
}
class F {
	void v() { }
	void f() {
		switch (v()) { default -> { } case null -> { } }
	}
}
