public class Main {
    interface A {
        Integer m() throws Throwable;
    }

    interface B<X extends Throwable> {
        Object m() throws X;
    }

    abstract static class E<T extends Throwable> implements A, B<T> {
        void test() {
            Integer l = m();
        }
    }
}
