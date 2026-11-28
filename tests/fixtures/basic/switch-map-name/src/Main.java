import java.util.function.Supplier;

public class Main {
    static class Inner {
        Supplier<String> s = () -> "inner";

        int pick(Color c) {
            switch (c) {
                case RED:
                    return 1;
                case GREEN:
                    return 2;
                default:
                    return 3;
            }
        }
    }

    Object anon = new Object() {
        public String toString() {
            return "anon";
        }
    };

    static int code(Color c) {
        return switch (c) {
            case RED -> 10;
            case GREEN -> 20;
            case BLUE -> 30;
        };
    }

    public static void main(String[] args) {
        Object local = new Object() {
            public String toString() {
                return "local";
            }
        };
        System.out.println(new Main().anon + " " + local);
        for (Color c : Color.values()) {
            System.out.println(c + " " + code(c) + " " + new Inner().pick(c));
        }
    }
}
