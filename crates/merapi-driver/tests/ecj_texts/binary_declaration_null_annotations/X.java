import org.eclipse.jdt.annotation.*;
class X {
	@NonNull String test(Base b, @Nullable String input) {
		return b.weaken(input);
	}
}
