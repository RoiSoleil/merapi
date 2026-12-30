class X {
	void v() { }
	void f() {
		switch (v()) { case String s -> { } }
	}
	void g() {
		switch (v()) { case String s -> { } default -> { } }
	}
}
