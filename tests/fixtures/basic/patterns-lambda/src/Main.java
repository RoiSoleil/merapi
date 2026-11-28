import java.util.List;
import java.util.function.Function;
import java.util.function.Predicate;

public class Main {
    record Point(int x, int y) {}
    record Bad(int v) {
        public int v() {
            throw new IllegalStateException("boom");
        }
    }

    public static void main(String[] args) {
        Predicate<Object> isLong = o -> o instanceof String s && s.length() > 2;
        Function<Object, String> show = o -> switch (o) {
            case Point(int x, int y) when x == y -> "diag " + x;
            case Point(int x, var y) -> "point " + x + "," + y;
            case String s -> "string " + s;
            default -> "other";
        };
        List<Object> values = List.of("abc", "x", new Point(1, 1), new Point(1, 2), 3);
        for (Object v : values) {
            System.out.println(isLong.test(v) + " " + show.apply(v));
        }
        Function<Object, Integer> bad = o -> o instanceof Bad(int v) ? v : -1;
        try {
            bad.apply(new Bad(1));
        } catch (MatchException e) {
            System.out.println("match exception: " + e.getCause().getMessage());
        }
        Runnable r = () -> {
            Object o = new Point(3, 4);
            if (!(o instanceof Point(var a, var b))) {
                return;
            }
            System.out.println(a + b);
        };
        r.run();
    }
}
