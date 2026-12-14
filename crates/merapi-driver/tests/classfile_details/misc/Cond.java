package misc;
class Cond {
    String m(java.util.function.Predicate<Object> p, Object o) {
        return p.test(o) ? "a"
            : "b";
    }
    int n(boolean b, int x) {
        int y = b
            ? x + 1
            : x - 1;
        return y;
    }
}
