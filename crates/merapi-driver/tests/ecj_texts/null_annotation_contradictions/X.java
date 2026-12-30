import org.eclipse.jdt.annotation.*;
import java.util.List;
class X {
	void f(@NonNull @Nullable String s) {}
	@Nullable @NonNull String g() { return null; }
	@NonNull @Nullable String h;
	String[] a = new String @NonNull @Nullable[] {};
	void i(List<@Nullable @NonNull ?> l) {}
}
