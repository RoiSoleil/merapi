class Main {
    public static void meth() {
        new Box<Main>().foo(new Box<>());
        new Box<Main>().foo(new Box<>() {});
    }
}

class Box<T> {
    private class Private {}

    Box() {}

    void foo(Box<Private> p) {}
}
