package deadstack;

public class Dead {
    static int f(int a, long b, int c) {
        return a;
    }

    static int exit(int n) {
        while (true) {
            try {
                break;
            } catch (RuntimeException e) {
                n = f(n, 1, f(n, 2, f(n, 3, 4)));
            }
        }
        return n;
    }

    static int again(int n) {
        while (n > 0) {
            try {
                continue;
            } catch (IllegalStateException e) {
                n += f(n, 1, n > 2 ? f(n, 2, 3) : f(n, 4, f(n, 5, 6)));
            }
        }
        return n;
    }
}
