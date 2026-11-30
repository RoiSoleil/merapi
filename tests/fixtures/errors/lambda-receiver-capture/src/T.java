import java.util.List;
import java.util.function.Function;

class T {
    static class Box<E> {
        E value;
        Box<E> next;

        E get() {
            return value;
        }
    }

    void fields(Box<?> b) {
        b.value = b.value;
    }

    void methods(Box<?> b) {
        b.value = b.get();
    }

    void lambda(List<Box<?>> boxes) {
        boxes.forEach(x -> x.value = x.next.value);
    }

    Function<Box<?>, Object> twice() {
        return x -> {
            x.next.value = x.get();
            return x.value;
        };
    }
}
