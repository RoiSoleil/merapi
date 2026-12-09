import java.util.function.*;

abstract class I {
    interface A { B m(int a, int b); }
    interface C { String m(int a, int b); }
    interface B { int m(int c); }
    interface D { Function<String, Integer> m(int a); }
    interface E { Supplier<Integer> m(int a); }

    abstract void one(C c);
    abstract void two(D d);
    abstract void two(E e);
    abstract void three(A a);
    abstract void three(D d);
    abstract void four(D d);
    abstract void four(E e);

    static Integer len(String s) { return 0; }
    static Integer len() { return 0; }

    void bar() {
        one((int a, int b) -> c -> 0);
        two((int a) -> s -> 0);
        three((int a, int b) -> c -> c);
        four((int a) -> I::len);
        two((int a) -> () -> 1);
    }
}
