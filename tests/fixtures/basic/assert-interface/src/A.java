public class A {
    enum E { X }

    static class N {
        void f(int x) {
            assert x > 0;
        }
    }

    interface I {
        int K = 3;

        default void g(int x) {
            assert x > 0 : "neg";
        }

        static String h(E e) {
            switch (e) {
                case X:
                    return "x";
                default:
                    return "?";
            }
        }
    }

    interface J {
        java.util.function.IntConsumer C = x -> {
            assert x != 1 : "one";
        };

        static void k(int x) {
            assert x != 2 : "two";
        }
    }
}
