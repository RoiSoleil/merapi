public class Main {
    static int classify(int x) {
        if (x < 0) {
            return -1;
        } else if (x == 0) {
            return 0;
        } else {
            return 1;
        }
    }
    static boolean isPrime(int n) {
        if (n < 2) return false;
        for (int i = 2; i * i <= n; i++) {
            if (n % i == 0) return false;
        }
        return true;
    }
    static int loopForever() {
        int i = 0;
        while (true) {
            i++;
            if (i > 10) return i;
        }
    }
    public static void main(String[] args) {
        System.out.println(classify(-5) + " " + classify(0) + " " + classify(9));
        int count = 0;
        for (int i = 0; i < 50; i++) {
            if (isPrime(i)) count++;
        }
        System.out.println(count);
        int k = 0;
        while (k < 5) {
            k += 2;
        }
        System.out.println(k);
        int d = 10;
        do {
            d -= 3;
        } while (d > 0);
        System.out.println(d);
        outer:
        for (int i = 0; i < 5; i++) {
            for (int j = 0; j < 5; j++) {
                if (j == 3) continue outer;
                if (i == 3) break outer;
                System.out.print(i * 10 + j + " ");
            }
        }
        System.out.println();
        int x = 0;
        block: {
            if (x == 0) break block;
            x = 100;
        }
        System.out.println(x);
        System.out.println(loopForever());
        int y;
        if (count > 3) {
            y = 1;
        } else {
            y = 2;
        }
        System.out.println(y);
        for (int i = 0, j = 10; i < j; i += 3, j--) {
            System.out.print(i + ":" + j + " ");
        }
        System.out.println();
        int z = 0;
        for (;;) {
            if (++z == 4) break;
        }
        System.out.println(z);
        boolean flag = true;
        while (flag) flag = false;
        System.out.println(flag);
        int w = 3;
        do w--; while (w > 0 && w != 1);
        System.out.println(w);
        if (w == 1 || w == 2) System.out.println("one or two");
        if (!(w > 0)) System.out.println("not positive"); else System.out.println("positive");
    }
}
