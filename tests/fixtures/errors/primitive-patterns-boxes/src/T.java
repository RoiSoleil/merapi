import java.io.Serializable;

class T {
    record R(int a) { }
    record B(Integer a, Comparable<?> b) { }

    static int box(int v) {
        return switch (v) {
            case Integer i -> 1;
        };
    }

    static int wide(int v) {
        return switch (v) {
            case Long l -> 1;
            case Serializable s -> 2;
        };
    }

    static int component(Object o) {
        return switch (o) {
            case R(Integer a) -> 1;
            case B(int a, byte b) -> 2;
            case R(String a) -> 3;
            default -> 0;
        };
    }

    static <X extends Integer> boolean tests(int v, X x, Comparable<?> c) {
        return v instanceof Integer i | x instanceof long l | c instanceof byte b | v instanceof Object;
    }

    static int selector(long v, boolean b) {
        return switch (v) {
            case Long l -> 1;
            default -> 2;
        } + switch (b) {
            case true -> 1;
            case true -> 2;
            default -> 3;
        };
    }
}
