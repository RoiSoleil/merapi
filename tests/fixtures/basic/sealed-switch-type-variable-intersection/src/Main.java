public class Main {
    sealed interface S permits A, B {}
    enum A implements S { P, Q }
    enum B implements S { R }
    sealed interface U permits C, D {}
    interface V {}
    record C() implements V, U {}
    record D() implements V, U {}

    static <T extends Enum<?> & S> int enums(T t) {
        return switch (t) {
            case A a -> a.ordinal();
            case B b -> 10;
        };
    }

    static <T extends V & U> int records(T t) {
        switch (t) {
            case C c:
                return 1;
            case D():
                return 2;
        }
    }

    static <T extends S & Comparable<?>, X extends T> String nested(X x) {
        return switch (x) {
            case A a -> "A" + a;
            case B b -> "B" + b;
        };
    }

    public static void main(String[] args) {
        System.out.println(enums(A.P) + " " + enums(A.Q) + " " + enums(B.R));
        System.out.println(records(new C()) + " " + records(new D()));
        System.out.println(nested(A.Q) + nested(B.R));
    }
}
