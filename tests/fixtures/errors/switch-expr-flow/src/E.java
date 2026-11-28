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
    static Object k(Object o) {
        switch (o) {
            case String s -> System.out.println(s);
        }
        return null;
    }
    static int m(int i) {
        int x;
        int y = switch (i) {
            case 1 -> { x = 1; yield 1; }
            case 2 -> { yield 2; }
            default -> { x = 3; yield 3; }
        };
        return x;
    }
    static int n(int i) {
        return switch (i) {
            case 1 -> { yield 1; System.out.println(); }
            default -> 3;
        };
    }
}
