public class Main {
    interface A<T extends Comparable<T>> {
    }

    record R<T extends Comparable<T>>(T t) implements A<T> {
    }

    interface I<T> {
    }

    record C<T>(T t) implements I<T> {
    }

    static boolean conditional(boolean b, A<? super Integer> x, A<? super Integer> y) {
        return (b ? x : y) instanceof R(var v) && v.toString().equals("1");
    }

    static boolean selected(int i, A<? super Integer> x, A<? super Integer> y) {
        return (switch (i) {
            case 1 -> x;
            case 2 -> {
                yield y;
            }
            default -> null;
        }) instanceof R(var v);
    }

    static int selector(boolean b, A<? super Integer> x, A<? super Integer> y) {
        return switch (b ? x : y) {
            case R(var v) -> 1;
            default -> 0;
        };
    }

    static int bounded(boolean b, I<? extends Number> x, I<? extends Integer> y) {
        return (b ? x : y) instanceof C(var v) ? v.intValue() : 0;
    }

    public static void main(String[] args) {
        R<Integer> r = new R<>(1);
        System.out.println(conditional(true, r, null) + " " + selected(2, null, r) + " " + selector(true, r, null));
        System.out.println(bounded(true, new C<>(2.5), null) + " " + bounded(false, null, new C<>(3)));
    }
}
