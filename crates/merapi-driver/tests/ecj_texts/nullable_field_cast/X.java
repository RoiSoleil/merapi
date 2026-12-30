import org.eclipse.jdt.annotation.*;
class X {
	@Nullable Object nullable;
	void test() {
		if (nullable instanceof Number) {
			((Number) nullable).intValue();
		}
	}
}
