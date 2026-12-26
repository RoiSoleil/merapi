sealed interface A<T> {
}

enum E implements A<Object> {
    X
}

record F<T>(T t) implements A<T> {
}

record Box<T>(A<T> a) {
}

class Uses {
    int object(Box<Object> box) {
        return switch (box) {
            case Box<Object>(F<Object> a) -> 0;
        };
    }

    int wildcard(Box<?> box) {
        return switch (box) {
            case Box<?>(F<?> a) -> 0;
        };
    }

    int raw(Box box) {
        return switch (box) {
            case Box(F a) -> 0;
        };
    }
}
