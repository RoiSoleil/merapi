public class P {
    sealed interface S permits A, B {}
    record A(int x) implements S {}
    record B(String s) implements S {}
    record R(S s, S t) {}
    enum E { X, Y, Z }

    static int dom(Object o) {
        return switch (o) {
            case CharSequence cs -> 1;
            case String s -> 2;
            default -> 3;
        };
    }

    static int dom2(Object o) {
        return switch (o) {
            default -> 1;
            case String s -> 2;
        };
    }

    static int both(Object o) {
        return switch (o) {
            case Object x -> 1;
            default -> 2;
        };
    }

    static int guard(Object o) {
        return switch (o) {
            case String s when false -> 1;
            default -> 2;
        };
    }

    static int notRecord(Object o) {
        if (o instanceof String(var x)) {
            return 1;
        }
        return 0;
    }

    static int count(Object o) {
        if (o instanceof A(int x, int y)) {
            return 1;
        }
        return 0;
    }

    static int incompatible(String s) {
        if (s instanceof Integer i) {
            return 1;
        }
        return 0;
    }

    static int scope(Object o) {
        if (o instanceof String s || s.isEmpty()) {
            return 1;
        }
        return 0;
    }

    static int constLabel(Object o) {
        return switch (o) {
            case 1 -> 1;
            default -> 2;
        };
    }

    static int fall(Object o) {
        switch (o) {
            case String s:
                System.out.println(s);
            case Integer i:
                System.out.println(i);
                break;
            default:
                break;
        }
        return 0;
    }
}
