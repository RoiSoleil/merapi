import org.eclipse.jdt.annotation.*;
class X {
	@NonNull @Nullable int i = 1;
	@Nullable @NonNull int j = 2;
	@NonNull @Nullable void m() {}
	@NonNull void a() {}
	@Nullable void b() {}
	@NonNull int f = 1;
	void ps(@NonNull int p) {}
	void local() { @Nullable int l = 1; }
}
