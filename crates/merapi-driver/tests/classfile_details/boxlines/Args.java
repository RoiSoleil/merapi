package boxlines;

class Args {
    Object f;
    Integer g;
    Integer[] h;
    static Boolean B;
    int a(int x, int y) {
        return java.util.Objects.hash(
            x, y,
            x + y);
    }
    void b(int a, boolean c) {
        String.format("a",
            a, c);
        String.format("a", 1,
            2);
        Integer q =
            a
            + 2;
        g =
            (
            a + 1);
        f = c
            ? a
            : 2L;
        Object[] o = {
            1,
            this
                .a(1,
                2),
            Args
                .B
        };
        int z = g
            + h[1]
            - this
                .g;
        for (
            Integer i :
            new int[] {1, 2}) {
            z += i;
        }
        for (
            int i :
            h) {
            z += i;
        }
        for (
            int i :
            java.util.List
                .of(1)) {
            z += i;
        }
        switch (
            g) {
            case 1:
        }
        if (
            B) {
            z = (int)
                f;
        }
    }
    Integer r(int x) {
        return
            x;
    }
    boolean c(java.util.List<Character> l, char k) {
        return l.isEmpty()
            && java.util.Objects.equals(l, (Character)
                l.get(0));
    }
    java.util.function.Function<Integer, Integer> l = x ->
        x
            + 1;
    java.util.function.IntFunction<Integer> m =
        Integer::valueOf;
    boolean o(int x) {
        return x > 0 && ((Object) (0 > 7 ? new StringBuilder().length() :
            Long.valueOf(4))) instanceof Integer i && i > 4;
    }

    static Integer box(Integer i) {
        return i;
    }

    int plus() {
        return box(
            +((100 <=
                3) ? 1
                : 3));
    }
}
