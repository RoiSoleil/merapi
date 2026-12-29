import java.util.function.Supplier;

public class Main {
    static final String NAME = "name";

    static class Failing {
        @Override
        public String toString() {
            throw new IllegalStateException();
        }
    }

    static String last(boolean b, Object o) {
        return b
                ? "x"
                : "a " + o + " b"
                + " c";
    }

    static String first(boolean b, Object o) {
        return b
                ? "a " + o
                + " b"
                + " c"
                : "x";
    }

    static String middle(boolean b, Object o, int i) {
        return b
                ? "x"
                : "a " + o + " b"
                + " c"
                + i;
    }

    static String elsewhere(boolean b, Object o, int i) {
        return b
                ? "x"
                : "a " + "b " + o +
                i;
    }

    static String numbers(boolean b, int i, int j) {
        return b
                ? "x"
                : i +
                j + "a"
                + "b" +
                (i
                + j);
    }

    static String block(boolean b, Object o) {
        return b
                ? "x"
                : o + """
                a
                """
                + "b";
    }

    static String unfolded(boolean b, Object o, int i) {
        return b
                ? "x"
                : "a " + o + " b"
                + i;
    }

    static String constants(boolean b, Object o) {
        return b
                ? "x"
                : "a " + o + NAME
                + "b"
                + NAME;
    }

    static String parenthesized(boolean b, Object o) {
        return b
                ? "x"
                : "a " + o + "b"
                + ("c"
                + "d");
    }

    static String nested(boolean b, Object o) {
        return b
                ? "x"
                : "a " + String.valueOf(b
                        ? o + "b"
                        + "c"
                        : "d"
                        + "e") + "f"
                + "g";
    }

    static boolean compared(boolean b, Object o) {
        return b
                ? o + "a"
                + "b" == NAME
                : NAME == o + "a"
                + "b";
    }

    static String literals(boolean b) {
        return b
                ? "a"
                + "b"
                : "c"
                + "d"
                + "e";
    }

    static Supplier<String> lambda(Object o) {
        return () -> "a " + o + "b"
                + "c";
    }

    static void line(Supplier<Object> value) {
        try {
            System.out.println(value.get());
        } catch (IllegalStateException e) {
            for (StackTraceElement at : e.getStackTrace()) {
                if (at.getClassName().equals("Main")) {
                    System.out.println(at.getMethodName() + " " + at.getLineNumber());
                    return;
                }
            }
        }
    }

    public static void main(String[] args) {
        for (Object o : new Object[] {"o", new Failing()}) {
            line(() -> last(false, o));
            line(() -> first(true, o));
            line(() -> middle(false, o, 1));
            line(() -> elsewhere(false, o, 1));
            line(() -> numbers(false, 1, 2));
            line(() -> block(false, o));
            line(() -> unfolded(false, o, 1));
            line(() -> constants(false, o));
            line(() -> parenthesized(false, o));
            line(() -> nested(false, o));
            line(() -> nested(true, o));
            line(() -> compared(true, o));
            line(() -> compared(false, o));
            line(() -> literals(true) + literals(false));
            line(() -> lambda(o).get());
        }
    }
}
