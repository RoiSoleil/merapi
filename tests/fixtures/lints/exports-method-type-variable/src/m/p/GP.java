package p;

import java.util.function.BinaryOperator;
import java.util.function.Supplier;

class T {
}

class E extends RuntimeException {
}

public class GP {
    public static <T> BinaryOperator<T> onlyOne() {
        return (a, b) -> a;
    }

    public static <T, E extends RuntimeException> BinaryOperator<T> onlyOne(Supplier<E> exception) {
        return (a, b) -> {
            throw exception.get();
        };
    }
}
