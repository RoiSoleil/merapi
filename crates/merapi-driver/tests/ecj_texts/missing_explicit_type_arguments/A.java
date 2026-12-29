class A {
    <T> A(T t) {}

    A(int t, char c) {
        <Missing>this(t);
    }

    A(String s, char c) {
        new <Missing>A(s);
        this.<Missing>m(s);
        this.<Missing>n(s);
        A.<String>n(s);
    }

    <T> void m(T t) {}

    void m(int i, char c) {}

    static <T> void n(T t) {}

    static void n(CharSequence s) {}
}
