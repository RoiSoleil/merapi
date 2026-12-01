interface Sink<T> {
    void accept(T t);
}

record R<T>(T t) implements Sink<String> {
    public void accept(String s) {}

    public void accept(T other) {}
}

record Box<X extends Number>(X x) {
    interface Inner<Y> {
        void put(Y y);
    }

    static class Impl<Z> implements Inner<Integer> {
        public void put(Integer i) {}

        public void put(Z z) {}
    }

    void put(X value) {}

    void put(Object value) {}
}
