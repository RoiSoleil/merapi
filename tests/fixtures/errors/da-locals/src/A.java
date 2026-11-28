public class A {
    boolean cond() {
        return true;
    }

    int simple() {
        int x;
        return x;
    }

    int ifElse(boolean b) {
        int x;
        if (b) {
            x = 1;
        }
        return x;
    }

    int ifBoth(boolean b) {
        int x;
        if (b) {
            x = 1;
        } else {
            x = 2;
        }
        return x;
    }

    int whileLoop() {
        int x;
        while (cond()) {
            x = 1;
        }
        return x;
    }

    int whileTrue() {
        int x;
        while (true) {
            x = 1;
            break;
        }
        return x;
    }

    int forLoop() {
        int x;
        for (int i = 0; i < 3; i++) {
            x = i;
        }
        return x;
    }

    int doLoop() {
        int x;
        do {
            x = 1;
        } while (cond());
        return x;
    }

    int andOr(boolean b) {
        int x;
        if (b && (x = 1) > 0) {
            return x;
        }
        if (b || (x = 2) > 0) {
            return x;
        }
        return 0;
    }

    int andOr2(boolean b) {
        int y;
        if (!(b || (y = 3) < 0)) {
            return y;
        }
        int z;
        boolean t = b ? (z = 1) > 0 : (z = 2) > 0;
        return z;
    }

    int ternary(boolean b) {
        int x;
        int y = b ? (x = 1) : 2;
        return x + y;
    }

    int compound() {
        int x;
        x += 1;
        int y;
        y++;
        return x + y;
    }

    int switchNoDefault(int k) {
        int x;
        switch (k) {
            case 1:
                x = 1;
                break;
            case 2:
                x = 2;
                break;
        }
        return x;
    }

    int switchDefault(int k) {
        int x;
        switch (k) {
            case 1:
                x = 1;
                break;
            default:
                x = 2;
        }
        return x;
    }

    int tryCatch() {
        int x;
        try {
            x = Integer.parseInt("1");
        } catch (NumberFormatException e) {
            System.out.println(x);
        }
        return x;
    }

    int tryFinally() {
        int x;
        try {
            x = 1;
        } finally {
            System.out.println(x);
        }
        return x;
    }

    int constantCond() {
        int x;
        if (false) {
            return x;
        }
        while (false) {
            System.out.println(x);
        }
        return 0;
    }

    int labeled(boolean b) {
        int x;
        out:
        {
            if (b) {
                break out;
            }
            x = 1;
        }
        return x;
    }

    void deadCode() {
        int x;
        return;
    }

    void arrays() {
        int[] a;
        a[0] = 1;
        int i;
        int[] b = new int[2];
        b[i] = 2;
    }
}
