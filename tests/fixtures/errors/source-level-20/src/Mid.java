public class Mid {
    record R(int x) {}
    static int a(int i, Object o) {
        int k = switch (i) {
            case 1, 2 -> 3;
            default -> 4;
        };
        if (o instanceof String s) {
            k++;
        }
        if (o instanceof R(int x)) {
            k += x;
        }
        switch (o) {
            case null -> k = 0;
            case Integer n -> k = n;
            default -> k = 1;
        }
        int _ = k;
        int _ = k + 1;
        return k;
    }
    static class B { B(int x) {} }
    static class C extends B {
        C(int y) {
            int z = y + 1;
            super(z);
        }
    }
}
