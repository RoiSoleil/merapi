interface Marker {
}

class ExtendsVar<T> extends T {
}

class ImplementsVar<T extends Marker> implements T {
}

class Duplicates {
    <T> void m(T t) {
    }

    <T> void m(T t) {
    }

    <U> U n(U u) {
        return u;
    }

    <V> Duplicates(V v) {
    }

    <W> Duplicates(W w) {
    }
}

public class Super {
}
