import java.util.List;

sealed interface A<T> {
}

enum E implements A<Object> {
    X
}

record Box<T>(A<T> a) {
}

class Uses {
    boolean captured(List<? extends Box<String>> list) {
        return list.get(0) instanceof Box(E e);
    }

    boolean unknown(List<? extends Box<?>> list) {
        return list.get(0) instanceof Box(A<String> a);
    }
}
