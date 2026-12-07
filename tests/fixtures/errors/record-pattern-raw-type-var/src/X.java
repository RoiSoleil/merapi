sealed interface I<T> {}
record R<T extends A<B>>(T t) implements I<T> {}
public class X {
    @SuppressWarnings("rawtypes")
	public static <T extends I> int foo(T t) {
        return switch(t) {
            case R(A<? extends B> p) -> 0;
            case R(var varp) -> 1;
        };
    }
}
class A<T> {}
abstract class B {}
class C extends B {}
