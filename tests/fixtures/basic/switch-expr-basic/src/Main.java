public class Main {
    enum Color { RED, GREEN, BLUE }

    static int a(int i) {
        return switch (i) {
            case 1 -> 10;
            case 2, 3 -> 20;
            default -> {
                int k = i * 2;
                yield k;
            }
        };
    }

    static String b(String s) {
        String r = switch (s) {
            case "a" -> "A";
            case "b" -> "B";
            default -> "?";
        };
        return r;
    }

    static int c(Color c) {
        return switch (c) {
            case RED -> 1;
            case GREEN -> 2;
            case BLUE -> 3;
        };
    }

    static long d(int i) {
        return switch (i) {
            case 1: yield 1;
            case 2: System.out.println("two");
            default: yield 5L;
        };
    }

    static boolean e(int i) {
        if (switch (i) { case 1 -> true; default -> false; }) {
            return true;
        }
        return false;
    }

    static void f(int i) {
        switch (i) {
            case 1 -> System.out.println("one");
            case 2 -> {
                System.out.println("two");
            }
            default -> System.out.println("other");
        }
    }

    static String g(Object o) {
        return "x" + switch (o.hashCode() % 2) {
            case 0 -> {
                try {
                    yield "even";
                } finally {
                    System.out.println("fin");
                }
            }
            default -> "odd";
        };
    }

    public static void main(String[] args) {
        System.out.println(a(1) + " " + a(3) + " " + a(7));
        System.out.println(b("a") + b("b") + b("z"));
        for (Color x : Color.values()) System.out.println(c(x));
        System.out.println(d(1) + " " + d(2) + " " + d(3));
        System.out.println(e(1) + " " + e(2));
        f(1); f(2); f(3);
        System.out.println(g(2) + g(3));
    }
}
