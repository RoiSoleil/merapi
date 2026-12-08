class Main {
    static class C<T> {}

    void test() {
        C<?> c1 = new C<? extends String>();
        C<?> c2 = new C<? super String>();
        C<?> c3 = new C<?>();
        C<?> c4 = new C<?>() {};
    }
}
