import java.util.List;
import java.util.function.Supplier;

public class Main {
    static int n;
    static List<String> list;

    @SuppressWarnings("unchecked")
    static <S> S cast(Object o) {
        return (S) o;
    }

    static Object rule() {
        return switch (n) {
            case 0 -> Main.<List<String>>cast("a");
            default -> null;
        };
    }

    static Object block() {
        return switch (n) {
            case 0 -> {
                yield Main.<List<String>>cast("a");
            }
            default -> list;
        };
    }

    static Object nested() {
        return switch (n) {
            case 0 -> switch (n) {
                case 0 -> Main.<List<String>>cast("a");
                default -> list;
            };
            default -> null;
        };
    }

    static Object conditional() {
        return n == 0 ? Main.<List<String>>cast("a") : list;
    }

    @SuppressWarnings("unchecked")
    static <T extends Comparable<T>> T variable(Object o) {
        return switch (n) {
            case 0 -> (T) o;
            default -> null;
        };
    }

    static int unboxed() {
        return switch (n) {
            case 0 -> Main.<Integer>cast(4);
            default -> 1;
        };
    }

    static void run(String name, Supplier<Object> body) {
        try {
            System.out.println(name + " " + body.get());
        } catch (ClassCastException e) {
            System.out.println(name + " ClassCastException");
        }
    }

    public static void main(String[] args) {
        run("rule", Main::rule);
        run("block", Main::block);
        run("nested", Main::nested);
        run("conditional", Main::conditional);
        run("variable", () -> Main.<String>variable("b"));
        run("unboxed", Main::unboxed);
    }
}
