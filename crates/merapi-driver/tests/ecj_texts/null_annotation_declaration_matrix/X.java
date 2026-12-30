import java.lang.annotation.*;
import org.eclipse.jdt.annotation.*;
import p.*;
class X {
	@AnnBoth void a() {}
	@AnnMethod void b() {}
	@AnnType void c() {}
	@NonNull void d() {}
	@Nullable void e() {}
	@AnnBoth @Nullable void f() {}
	@NonNull @Nullable void g() {}
	@AnnBoth @Nullable int i1 = 1;
	@NonNull @Nullable int i2 = 2;
	@Nullable @NonNull int i3 = 3;
	@AnnBoth int i4 = 1;
	@Nullable int i5 = 1;
	@AnnBoth @Nullable String s1;
	@Nullable @AnnBoth int i6 = 1;
	@NonNull @Nullable String s2;
	void p(@AnnBoth int a, @Nullable int b, @NonNull int c) {}
	void q() { @AnnBoth int a = 1; @Nullable int b = 2; }
}
