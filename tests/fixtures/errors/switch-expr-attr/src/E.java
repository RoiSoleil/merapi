public class E {
    enum Color { RED, GREEN, BLUE }
    static int a(int i) {
        return switch (i) {
            case 1 -> { System.out.println(); }
            default -> 2;
        };
    }
    static int b(int i) {
        return switch (i) {
            case 1: yield 3;
            default: System.out.println();
        };
    }
    static int c(Color c) {
        return switch (c) {
            case RED -> 1;
            case GREEN -> 2;
        };
    }
    static int d(int i) {
        int x = switch (i) {
            case 1 -> "a";
            default -> 2;
        };
        return x;
    }
    static void e(int i) {
        yield 3;
    }
    static int f(int i) {
        for (;;) {
            int x = switch (i) {
                case 1 -> { break; }
                case 2 -> { continue; }
                case 3 -> { return 3; }
                default -> 4;
            };
        }
    }
    static int g(int i) {
        return switch (i) {
        };
    }
    static int h(int i) {
        return switch (i) {
            default -> throw new RuntimeException();
        };
    }
    static Object k(Object o) {
        switch (o) {
            case String s -> System.out.println(s);
        }
        return null;
    }
}
