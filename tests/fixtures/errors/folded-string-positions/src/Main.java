import java.util.function.IntSupplier;

class Main {
    int last(String s) {
        return "a " + s + " b"
                + " c";
    }

    int middle(String s, int i) {
        return "a " + s + " b"
                + " c"
                + i;
    }

    int elsewhere(String s, int i) {
        return "a " + "b " + s +
                i;
    }

    int block(String s) {
        return s + """
                a
                """
                + "b";
    }

    int literals() {
        return "a"
                + "b";
    }

    int unfolded(String s, int i) {
        return "a " + s + " b"
                + i;
    }

    int parenthesized(String s) {
        return s
                + ("b"
                + "c");
    }

    void operands(String s) {
        int i = "a" + s + "b"
                + "c";
        i = "a" + s + "b"
                + "c";
        boolean b = !("a" + s + "b"
                + "c");
        b = s + "a"
                + "b" == 1;
        take("a" + s + "b"
                + "c");
        if ("a" + s + "b"
                + "c") {
        }
        Integer cast = (Integer) ("a" + s + "b"
                + "c");
        i = b ? 1 : "a" + s + "b"
                + "c";
        s = "a" + "b"
                + missing
                + s;
        i = "a" + s + "b"
                + "c" - 1;
    }

    void arguments(String s, boolean b, int k) {
        take(b ? 1 : "a" + s + "b"
                + "c");
        take(switch (k) {
            case 1 -> "a" + s + "b"
                    + "c";
            default -> 1;
        });
        supply(() -> "a" + s + "b"
                + "c");
        supply(() -> {
            return "a" + s + "b"
                    + "c";
        });
    }

    void take(int i) {
    }

    void supply(IntSupplier supplier) {
    }
}
