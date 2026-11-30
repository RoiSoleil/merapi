import java.util.Collection;
import java.util.List;
import java.util.function.Function;

class T {
    static <X> Collection<? extends Number> numbers(String s) {
        return null;
    }

    static <E> List<E> one(E e) {
        return null;
    }

    Function<String, List<Number>> wrongReturn() {
        return T::numbers;
    }

    Function<List<?>, List<String>> wrongArg() {
        return T::one;
    }
}
