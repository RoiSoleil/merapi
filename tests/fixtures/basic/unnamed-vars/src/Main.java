import java.util.List;
import java.util.function.BiFunction;

public class Main {
    record Box(Object o) {}
    record Pair(Object a, Object b) {}
    sealed interface T permits A, B {}
    record A(int v) implements T {}
    record B(String s) implements T {}

    static int count(List<String> l) {
        int n = 0;
        for (String _ : l) {
            n++;
        }
        return n;
    }

    static int parse(String s) {
        try {
            return Integer.parseInt(s);
        } catch (NumberFormatException _) {
            return -1;
        }
    }

    static String kind(Object o) {
        return switch (o) {
            case Box(String _) -> "box of string";
            case Box(_) -> "box";
            case Pair(Integer _, var b) -> "pair " + b;
            case Pair(_, _) -> "pair";
            default -> "other";
        };
    }

    static String t(T t) {
        return switch (t) {
            case A _, B _ -> "ab";
        };
    }

    public static void main(String[] args) {
        int _ = parse("1");
        BiFunction<Integer, Integer, Integer> f = (a, _) -> a;
        System.out.println(count(List.of("x", "y")) + " " + parse("x") + " " + f.apply(3, 4));
        System.out.println(kind(new Box("s")) + ", " + kind(new Box(1)) + ", " + kind(new Pair(1, 2)) + ", " + kind(new Pair("a", 2)) + ", " + kind(3));
        System.out.println(t(new A(1)) + t(new B("")));
        if (new Box(3) instanceof Box(Integer _)) {
            System.out.println("yes");
        }
    }
}
