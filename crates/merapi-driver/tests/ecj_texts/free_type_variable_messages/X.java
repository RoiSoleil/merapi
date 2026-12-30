import org.eclipse.jdt.annotation.*;
class X<T extends @Nullable Number> {
	void m(T t) {
		@NonNull Object x = t;
	}
	T provide() { return null; }
	void n() {
		@NonNull Object t = provide();
	}
}
