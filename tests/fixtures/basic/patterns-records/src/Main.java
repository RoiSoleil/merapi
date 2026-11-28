public class Main {
    sealed interface Shape permits Circle, Square {}
    record Circle(int r) implements Shape {}
    record Square(int s) implements Shape {}
    record Box(Object o) {}
    record Pair<A, B>(A a, B b) {}
    record Wrapper(Shape shape) {}

    static String box(Box b) {
        return switch (b) {
            case Box(String s) -> "string " + s;
            case Box(Integer i) -> "int " + i;
            case Box(Number n) -> "number " + n;
            case Box(Object o) -> "object " + o;
        };
    }

    static String guarded(Object o) {
        switch (o) {
            case Box(String s) when s.isEmpty() -> {
                return "empty";
            }
            case Box(String s) -> {
                return "string " + s;
            }
            case Box(Integer i) when i > 0 -> {
                return "positive";
            }
            case Box(var x) -> {
                return "other box " + x;
            }
            default -> {
                return "not a box";
            }
        }
    }

    static int pair(Pair<Shape, Shape> p) {
        return switch (p) {
            case Pair<Shape, Shape>(Circle a, Circle b) -> 1;
            case Pair<Shape, Shape>(Circle a, Square b) -> 2;
            case Pair<Shape, Shape>(Square a, Circle b) -> 3;
            case Pair<Shape, Shape>(Square a, Square b) -> 4;
        };
    }

    static int wrapper(Wrapper w) {
        return switch (w) {
            case Wrapper(Circle(int r)) -> r;
            case Wrapper(Square(int s)) -> s * 10;
        };
    }

    static String broken(Object o) {
        try {
            if (o instanceof Pair(var a, var b)) {
                return "pair " + a + b;
            }
            return "no";
        } catch (MatchException e) {
            return "match exception " + e.getCause().getClass().getSimpleName();
        }
    }

    record Faulty(int v) {
        public int v() {
            throw new IllegalStateException();
        }
    }

    static String faulty(Object o) {
        try {
            return switch (o) {
                case Faulty(int v) -> "v" + v;
                default -> "other";
            };
        } catch (MatchException e) {
            return "match exception " + e.getCause().getClass().getSimpleName();
        }
    }

    public static void main(String[] args) {
        System.out.println(box(new Box("a")) + ", " + box(new Box(1)) + ", " + box(new Box(2.5)) + ", " + box(new Box(null)));
        for (Object o : new Object[] {new Box(""), new Box("x"), new Box(3), new Box(-3), "s"}) {
            System.out.println(guarded(o));
        }
        Shape c = new Circle(1);
        Shape s = new Square(2);
        System.out.println(pair(new Pair<>(c, c)) + pair(new Pair<>(c, s)) + pair(new Pair<>(s, c)) + pair(new Pair<>(s, s)));
        System.out.println(wrapper(new Wrapper(c)) + wrapper(new Wrapper(s)));
        System.out.println(broken(new Pair<>(1, 2)) + " " + broken("x"));
        System.out.println(faulty(new Faulty(1)) + " " + faulty(2));
    }
}
