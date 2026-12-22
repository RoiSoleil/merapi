public class Main {
    static boolean p = true;
    static int n;
    static int k;
    static byte b = -1;
    static short s = 300;
    static char c = 'c';
    static int i = 16777217;
    static long l = 1L << 40;
    static float f = 1.5f;
    static double d = 0.1;
    static Integer boxed = 7;
    static String text = "a";
    static short[] shorts = new short[1];

    static short widen(short value) {
        return value;
    }

    static short byteToShort() {
        short local = b;
        s = b;
        shorts[0] = b;
        return widen(b);
    }

    static Object boxedShort() {
        return p ? b : s;
    }

    static double conditional() {
        double x = p ? i : b;
        x += p ? c : boxed;
        return p ? n == 0 ? i : c : x;
    }

    static double switchOperand() {
        return d + switch (n) {
            case 0 -> i;
            default -> b;
        };
    }

    static double switchInConditional() {
        return p ? switch (n) {
            case 0:
                k++;
                yield i;
            default:
                yield s;
        } : d;
    }

    static double conditionalInSwitch() {
        return -(double) switch (n) {
            case 0 -> p ? i : c;
            default -> boxed;
        };
    }

    static float throughLong() {
        return p ? switch (n) {
            case 0 -> i;
            default -> l;
        } : c;
    }

    static double smallThroughFloat() {
        return p ? switch (n) {
            case 0 -> c;
            default -> b;
        } : f;
    }

    static byte narrowed() {
        return (byte) switch (n) {
            case 0 -> l;
            default -> i;
        };
    }

    static double parenthesized() {
        return p ? (n == 0 ? i : b) : d;
    }

    static double explicitCast() {
        return p ? (long) i : b;
    }

    static long sameTypeCast() {
        return (int) switch (n) {
            case 0 -> i;
            default -> b;
        };
    }

    static double constantCondition() {
        return true ? i : l;
    }

    static double constantResults() {
        return p ? 5 : l == 0 ? 'x' : 7L;
    }

    static double stringSwitch() {
        return d * switch (text) {
            case "a" -> i;
            default -> b;
        };
    }

    static double patternSwitch(Object o) {
        return d * switch (o) {
            case String x -> i;
            default -> b;
        };
    }

    static int narrowedWithTry() {
        return (short) switch (n) {
            case 0 -> {
                try {
                    yield i;
                } finally {
                    k++;
                }
            }
            default -> b;
        };
    }

    static <T> T cast(Object o) {
        return (T) o;
    }

    static double genericResult() {
        return p ? switch (n) {
            case 0 -> Main.<Integer>cast(boxed + 16777210);
            default -> f;
        } : c;
    }

    static Object genericResultInParentheses() {
        Object o = p ? (n == 0 ? c : switch (n) {
            case 1 -> Main.<Integer>cast(i);
            default -> l;
        }) : f;
        return o;
    }

    static boolean compared() {
        return switch (n) {
            case 0 -> i;
            default -> b;
        } < l;
    }

    public static void main(String[] args) {
        for (int round = 0; round < 4; round++) {
            p = (round & 1) == 0;
            n = round >> 1;
            System.out.println(byteToShort() + " " + boxedShort() + " " + conditional());
            System.out.println(switchOperand() + " " + switchInConditional() + " " + conditionalInSwitch());
            System.out.println(throughLong() + " " + smallThroughFloat() + " " + narrowed());
            System.out.println(parenthesized() + " " + explicitCast() + " " + sameTypeCast());
            System.out.println(constantCondition() + " " + constantResults() + " " + stringSwitch());
            System.out.println(patternSwitch("a") + " " + narrowedWithTry() + " " + compared());
            System.out.println(genericResult() + " " + genericResultInParentheses());
        }
    }
}
