public class Main {
    interface X0 { }
    sealed interface X1 extends X0 permits X3, X5, X6 { }
    static sealed class X3 implements X1 permits X5 { }
    static non-sealed class X5 extends X3 implements X1 { }
    static non-sealed abstract class X6 extends X5 implements X1 { }

    static int select(X1 v) {
        return switch (v) {
            case X6 q -> 0;
        };
    }
}
