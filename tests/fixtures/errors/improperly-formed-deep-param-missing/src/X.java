import java.lang.ref.Reference;
public class X<T> {
	class Other<U> {
		class Deeply {
			class Inside<V> {
			}
		}
	}
	Reference<X<String>.Other<Thread>.Deeply.Inside> u;
}
