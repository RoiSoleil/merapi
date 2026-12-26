class A {
    sealed interface P permits X, X { }
    record X() implements P { }
    sealed interface R { }
    static non-sealed final class Z implements R { }
    sealed interface S { }
    record W() implements S { }
    void m() {
        class L {
            record V() implements S { }
            enum E implements S { X }
        }
        Object o = new Object() { final class U implements S { } };
        Runnable r = () -> { interface I { final class T implements S { } } };
    }
}
