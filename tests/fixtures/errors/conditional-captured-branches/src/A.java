import java.util.List;

class A {
    sealed interface S<T> {
    }

    static final class B implements S<String> {
    }

    void add(boolean b, List<? super Integer> x, List<? super Integer> y, List<Integer> z) {
        (b ? x : y).add(1);
        (b ? x : z).add(1);
        (b ? x : null).add(1);
    }

    void local(int i, List<? super Integer> x, List<? super Integer> y) {
        var z = switch (i) {
            case 0 -> x;
            default -> y;
        };
        z.add(1);
        x = i > 0 ? x : y;
    }

    boolean tested(boolean b, S<? extends Number> x, S<? extends Number> y) {
        return (b ? x : y) instanceof B;
    }

    Object cast(boolean b, S<? extends Number> x, S<? extends Number> y) {
        return (B) (b ? x : y);
    }
}
