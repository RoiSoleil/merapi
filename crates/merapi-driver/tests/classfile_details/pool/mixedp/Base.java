package pool.mixedp;

public class Base {
    protected int m() {
        return 1;
    }

    protected int m(int x) {
        return x + 1;
    }

    protected int n() {
        return 2;
    }

    protected static int sm(int x) {
        return x + 2;
    }

    protected int f = 3;
    protected int g = 4;
}
