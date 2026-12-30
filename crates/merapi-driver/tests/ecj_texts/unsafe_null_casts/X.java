import org.eclipse.jdt.annotation.*;
interface MyList<T> extends java.util.Collection<T> { T get(int i); T getAny(); }
class X {
	@Nullable Object f;
	static @NonNull X casting(@Nullable Object o) {
		return (@NonNull X) o;
	}
	void deref() {
		((@NonNull Object) f).hashCode();
	}
	@NonNull Object local() {
		@NonNull Object x = (@NonNull Object) f;
		return x;
	}
	@NonNull Object unchecked(MyList<@Nullable String> list) {
		return ((@NonNull MyList<@NonNull String>) list).getAny().toUpperCase();
	}
}
