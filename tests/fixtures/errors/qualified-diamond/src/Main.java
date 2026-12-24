class Main<U> {
    class Foo<V> { Foo(V x) { } }
    class Bar { }
    static class SN<V> { }
    void a() {
        Foo<Integer> f1 = new Main<U>.Foo<>(1);
        Foo<Integer> f2 = new Main<U>.Foo<>(1) { };
        Main<String>.Foo<Integer> f3 = new Main<String>.Foo<>(1);
        Main<?>.Foo<String> f4 = new Main.Foo<>("");
        Main.Foo f5 = new Main.Foo("");
        Main.SN<String> f6 = new Main.SN<>();
        var f7 = new Main.Foo<>("") { };
        Object f8 = new Main<U>.Bar();
    }
}
