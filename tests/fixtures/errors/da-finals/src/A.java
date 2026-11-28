public class A {
    final int a;
    final int b;
    final int c = 3;
    static final int S;
    static final int T;
    int plain = a;

    static {
        S = 1;
        S = 2;
    }

    {
        b = 1;
    }

    A() {
        a = 1;
        b = 2;
    }

    A(int x) {
        this();
        a = x;
    }

    A(boolean flag) {
        if (flag) {
            a = 1;
            return;
        }
        int r = this.a;
    }

    A(String s) {
        for (int i = 0; i < 2; i++) {
            a = i;
        }
    }

    void locals(final int p, int[] arr) {
        p = 1;
        for (final int x : arr) {
            x = 2;
        }
        final int z;
        z = 1;
        z = 2;
        final int w;
        while (arr.length > 0) {
            w = 1;
        }
        final int q;
        if (arr.length > 1) {
            q = 1;
        } else {
            q = 2;
        }
        int sum = q;
        final int k;
        k++;
        try {
            sum++;
        } catch (final RuntimeException e) {
            e = null;
        }
        try {
            sum++;
        } catch (IllegalStateException | IllegalArgumentException e) {
            e = null;
        }
        final int u;
        switch (sum) {
            case 1:
                u = 1;
            case 2:
                u = 2;
                break;
            default:
                u = 3;
        }
        final int v;
        do {
            v = 4;
        } while (sum++ < 10);
    }
}

class B {
    final int f;
    static final String NAME;
}

class C {
    final int g;

    C() {
    }

    C(int x) {
        g = x;
        g = x + 1;
    }
}
