import org.eclipse.jdt.annotation.*;
import p.*;
class X {
	@DeclNN int x = 1;
	@DeclNN long l = 1;
	@DeclNull int y = 1;
	@DeclNull long k = 1;
	void p(@DeclNN int a, @DeclNN long b, @DeclNull int c, @DeclNull long d, @DeclNN String e) {}
	void q() { @DeclNN int a = 1; @DeclNN long b = 1; @DeclNull int c = 1; @DeclNull long d = 1; }
	@DeclNN int rm() { return 1; }
	@DeclNull long rl() { return 1; }
	@DeclNN void vm() {}
	@DeclNull void vn() {}
	@NonNull int pn = 1;
	@Nullable int pnn = 1;
	@NonNull void vpn() {}
	@NonNull @DeclNull int cf = 1;
	@DeclNN @Nullable int cf2 = 1;
	@NonNull @DeclNull void cv() {}
}
