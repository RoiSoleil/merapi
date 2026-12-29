import java.lang.annotation.*;
import static java.lang.@T Math.max;
import java.util.@T(1) concurrent.*;
class A {
	int f = @T A.g;
	static int g;
	int h = @T A.g + 1, i = @T A.m(2);
	static int m(int a) { return a; }
	Object o = @T int.class, p = A @T [].class, q = int @T @U [].class;
	Object r() { return @T A.this; }
	<X> @T void s() { }
	void t(A a) {
		a.@T g = 1;
		a = @T(value = 2) A.this;
		Missing b;
	}
}
sealed interface S permits @T P { }
final class P implements S { }
@Target(ElementType.TYPE_USE) @interface T { int value() default 0; }
@Target(ElementType.TYPE_USE) @interface U { }
