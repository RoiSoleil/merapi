public class Main {
    static int a(int k) {
        int r = switch (k) {
            case 1 -> 10;
            case 2 -> {
                int t = k * 2;
                yield t;
            }
            default -> 0;
        };
        return r;
    }

    static String b(Object o) {
        String s;
        s = switch (o) {
            case String x -> x;
            case Integer i when i > 3 -> "big";
            default -> "x";
        };
        return s;
    }

    static int c(String k) {
        return switch (k) {
            case "a": yield 1;
            default: yield 2;
        } + 1;
    }

    public static void main(String[] args) {
        System.out.println(a(1) + a(2) + a(3) + b("s") + b(5) + b(1) + c("a") + c("b"));
    }
}
