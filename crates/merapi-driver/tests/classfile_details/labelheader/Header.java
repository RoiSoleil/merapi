package labelheader;

public class Header {
    static int each(int n) {
        int s = 0;
        outer:
        for (int x : f(switch (n) { case 0 -> 1; default -> 2; })) {
            for (int y = 0; y < 3; y++) {
                if (y == 1) continue outer;
                s += x;
            }
        }
        return s;
    }

    static int init(int n) {
        int s = 0;
        outer:
        for (int i = switch (n) { case 0: while (n < 5) n++; yield n; default: yield 0; }; i < 9; i++) {
            for (int y = 0; y < 3; y++) {
                if (y == 1) continue outer;
                s += i;
            }
        }
        return s;
    }

    static int[] f(int n) {
        return new int[] {n, 2};
    }
}
