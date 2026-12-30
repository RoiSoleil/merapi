import org.eclipse.jdt.annotation.*;
class X {
	@NonNull X() {}
	boolean f(Object o) { return o instanceof @Nullable String; }
}
