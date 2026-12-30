import p.*;
class X {
	@DeclNN void a() {}
	@DeclNN int f = 1;
	@DeclNull int g = 1;
	@DeclNN @DeclNull int h = 1;
	void p(@DeclNull int a) {}
	void q() { @DeclNull int a = 1; }
	@DeclNN String s;
}
