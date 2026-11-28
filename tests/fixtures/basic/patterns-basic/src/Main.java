import java.util.List;

public class Main {
    sealed interface Shape permits Circle, Square, Rect {}
    record Circle(double r) implements Shape {}
    record Square(int side) implements Shape {}
    record Rect(int w, int h) implements Shape {}
    record Box<T>(T value) {}
    record Pair(Object a, Object b) {}
    enum Color { RED, GREEN }

    static String inst(Object o) {
        if (o instanceof String s && s.length() > 2) {
            return "long string " + s;
        }
        if (!(o instanceof Integer i)) {
            return "not int";
        }
        return "int " + (i + 1);
    }

    static double area(Shape s) {
        return switch (s) {
            case Circle c -> Math.PI * c.r() * c.r();
            case Square sq -> sq.side() * sq.side();
            case Rect(int w, int h) -> w * h;
        };
    }

    static String describe(Object o) {
        return switch (o) {
            case null -> "null";
            case Integer i when i > 10 -> "big " + i;
            case Integer i -> "int " + i;
            case String s -> "str " + s;
            case Color c -> "color " + c;
            case Box(String s) -> "box of string " + s;
            case Box(var v) -> "box " + v;
            case int[] arr -> "ints " + arr.length;
            default -> "other";
        };
    }

    static String colors(Color c) {
        switch (c) {
            case null -> { return "none"; }
            case RED -> { return "r"; }
            case Color x when x.ordinal() == 1 -> { return "g"; }
            default -> { return "?"; }
        }
    }

    static String pair(Pair p) {
        if (p instanceof Pair(String a, Integer b)) {
            return a + b;
        }
        if (p instanceof Pair(var a, Pair(var x, var y))) {
            return "nested " + a + x + y;
        }
        return "no";
    }

    static int stmt(Object o) {
        int r;
        switch (o) {
            case String s:
                r = s.length();
                break;
            case Integer i:
                r = i;
                break;
            default:
                r = -1;
        }
        return r;
    }

    static boolean loop(List<Object> list) {
        int i = 0;
        while (!(list.get(i) instanceof String s)) {
            i++;
        }
        return s.isEmpty();
    }

    public static void main(String[] args) {
        System.out.println(inst("abcd") + " " + inst("a") + " " + inst(4));
        System.out.println(area(new Circle(1)) + " " + area(new Square(3)) + " " + area(new Rect(2, 5)));
        for (Object o : new Object[] {null, 42, 3, "s", Color.GREEN, new Box<>("x"), new Box<>(1), new int[3], 2.0}) {
            System.out.println(describe(o));
        }
        System.out.println(colors(null) + colors(Color.RED) + colors(Color.GREEN));
        System.out.println(pair(new Pair("a", 1)) + pair(new Pair(1, new Pair(2, 3))) + pair(new Pair(1, 2)));
        System.out.println(stmt("abc") + stmt(5) + stmt(2.0));
        System.out.println(loop(List.of(1, 2, "")));
    }
}
