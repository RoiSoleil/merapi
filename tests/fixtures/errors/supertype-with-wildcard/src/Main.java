import java.util.ArrayList;
import java.util.List;

class Main<T> {
    interface I<A> {}
    static class B<A> { B() {} }
    class A1 extends B<?> {}
    class A2 extends B<? extends String> {}
    class A3 implements I<?> {}
    class A4 implements I<String>, Comparable<? super A4> { public int compareTo(Object o) { return 0; } }
    interface A5 extends I<?> {}
    enum A6 implements I<?> { X }
    record A7() implements I<?> {}
    class A8 extends B<List<?>> {}
    class A9 extends ArrayList<?> {}
    void m() {
        class L extends B<?> {}
        class M implements I<?> {}
    }
}
