import q.*;
import q.Y1;

public class Main {
    @interface Holds {
        Class<?> value();
    }

    static Y1 field;
    static Y1[] array = new Y1[0];

    static Object widen(Y1 y) {
        return y;
    }

    static Y1 same(Object o) {
        return (Y1) o;
    }

    @Holds(Y1.class)
    static boolean test(Object o, Y1 y) {
        return o instanceof Y1 || y == null || o == y;
    }

    static int constant() {
        return I1.K;
    }

    static Object members(Y1 y) {
        return y.f;
    }

    static java.util.List<Y1> list() {
        java.util.List<Y1> l = new java.util.ArrayList<>();
        l.add(field);
        return l;
    }

    public static void main(String[] args) {
        System.out.println(widen(null) + " " + (same(null) == null) + " " + test("", null) + " " + constant() + " " + list().size()
                + " " + array.length);
    }
}
