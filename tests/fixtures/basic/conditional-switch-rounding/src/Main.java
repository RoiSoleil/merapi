public class Main {
    static boolean p = true;
    static int n;
    static int i = 16777217;
    static long l = 9007199254740993L;
    static float f = 1.5f;
    static double d = 1.5;

    static double conditional() {
        return p ? i : f;
    }

    static double switchOperand() {
        return 0.0 + switch (n) {
            case 0 -> i;
            default -> f;
        };
    }

    static Object switchInConditional() {
        Object o = p ? switch (n) {
            case 0 -> i;
            default -> f;
        } : 1.5;
        return o;
    }

    static int castToInt() {
        return (int) switch (n) {
            case 0 -> i;
            default -> f;
        };
    }

    static long castToLong() {
        return (long) switch (n) {
            case 0 -> l;
            default -> d;
        };
    }

    static double constant() {
        return p ? 16777217 : f;
    }

    static double parenthesized() {
        return 0.0 + (p ? i : f);
    }

    static <T> T cast(Object o) {
        return (T) o;
    }

    static double castResult() {
        return p ? (int) switch (n) {
            case 0 -> Main.<Integer>cast(i);
            default -> 1;
        } : f;
    }

    public static void main(String[] args) {
        System.out.println(conditional());
        System.out.println(switchOperand());
        System.out.println(switchInConditional());
        System.out.println(castToInt());
        System.out.println(castToLong());
        System.out.println(constant());
        System.out.println(parenthesized());
        System.out.println(castResult());
    }
}
