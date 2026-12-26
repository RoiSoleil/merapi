class A {
    static class S {
    }

    static class G<T> {
        G(T t) {
        }
    }

    static <T> T id(T t) {
        return t;
    }

    Object o = new G<>(id(new S() {
    })) {
    };
}
