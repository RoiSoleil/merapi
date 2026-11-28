public class Prim {
    record Box<T>(T t) {}
    record I(int v) {}
    static int f(Object o) {
        if (o instanceof Box<?>(Integer n)) return n;
        if (o instanceof I(int v)) return v;
        return -1;
    }
    static int g(Box<Integer> b) {
        if (b instanceof Box<Integer>(int x)) return x;
        return 0;
    }
    static boolean t(long l, Object o) {
        return l instanceof long || o instanceof int;
    }
    static int h(Object o) {
        if (o instanceof int i) return i;
        return 0;
    }
    static int k(I r) {
        return switch (r) {
            case I(long l) -> (int) l;
        };
    }
}
