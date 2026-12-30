import org.eclipse.jdt.annotation.*;
class X {
	@NonNull Object nn = new Object();
	@Nullable Object f;
	Object un;
	Object m1() { return (@NonNull Object) nn; }
	@NonNull Object m2() { return (@NonNull Object) nn; }
	@Nullable Object m3() { return (@Nullable Object) f; }
	Object m4() { return (@NonNull Object) null; }
	Object m5() { return (Object) (@NonNull Object) null; }
	void m6() {
		Object a = (@NonNull Object) nn;
		Object b = (@Nullable Object) f;
		@NonNull Object c = (@NonNull Object) nn;
		@Nullable Object d = (@Nullable Object) f;
		Object e = (@NonNull Object) null;
		Object g = (Object) (@NonNull Object) null;
		Object h = (Object) (@NonNull Object) nn;
		Object i = (@NonNull Object) un;
		Object j = (@Nullable Object) un;
		Object k = (@NonNull Object) f;
		Object l = (@Nullable Object) nn;
		((@NonNull Object) nn).hashCode();
		((@NonNull Object) f).hashCode();
		take((@NonNull Object) f);
		boolean eq = ((@NonNull Object) f) == un;
	}
	void take(Object o) {}
}
