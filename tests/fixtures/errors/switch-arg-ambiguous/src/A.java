public class A {
    static void eq(long a, long b) { }
    static void eq(Object a, Object b) { }

    void m(int x, Integer boxed) {
        eq(switch (x) {
            case 1 -> boxed;
            default -> 4;
        }, 7);
    }
}
