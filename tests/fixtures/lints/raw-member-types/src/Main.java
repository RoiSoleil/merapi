class Main<T> {
    class Inner {}

    class Generic<U> {}

    interface Holder<X> {}

    interface Sub extends Holder<Inner> {}

    static class Nested extends Inner {
        Nested(Main<String> m) {
            m.super();
        }
    }

    void m(Main raw) {
        Object o = raw.new Inner();
    }
}

class Raw {
    Object o = new Main() {
        Object inner() {
            return new Inner();
        }
    };
}
