import java.util.function.Consumer;

class Test {
    static <A, B extends A, C extends A, D extends C> void rejected(D d, A a, Consumer<? super B> b, Consumer<? super C> c) {
    }

    static <A, D extends C, C extends A, B extends A> void accepted(D d, A a, Consumer<? super B> b, Consumer<? super C> c) {
    }

    static void test(Consumer<Number> b, Consumer<String> c) {
        rejected(null, 2L, b, c);
        accepted(null, 2L, b, c);
    }
}
