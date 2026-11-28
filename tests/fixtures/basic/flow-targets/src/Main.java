public class Main {
    static int a() {
        while (true) {
            break;
        }
        return 1;
    }
    static int b(boolean stop) {
        while (true) {
            if (stop) return 2;
        }
    }
    static int c() {
        int n = 0;
        inner:
        while (n < 10) {
            n++;
            if (n % 2 == 0) continue inner;
            if (n > 6) break inner;
        }
        return n;
    }
    static int d(int x) {
        int r = 0;
        if (x > 0) r = 1;
        if (x > 1) {
            r += 10;
        }
        if (x < 0) {
        } else r += 100;
        return r;
    }
    public static void main(String[] args) {
        System.out.println(a() + " " + b(true) + " " + c());
        System.out.println(d(-1) + " " + d(1) + " " + d(2));
    }
}
