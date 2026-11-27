public class Main {
    static long fact(int n) { return n <= 1 ? 1L : n * fact(n - 1); }
    public static void main(String[] args) {
        long l = 1L << 40;
        System.out.println(l);
        System.out.println(l + 3 * 2);
        System.out.println(fact(20));
        System.out.println(Long.MAX_VALUE + 1);
        System.out.println(l >>> 3);
        System.out.println(l >> 65);
        long m = 7;
        m *= 3;
        m <<= 2L;
        System.out.println(m);
        m++;
        System.out.println(m);
        double d = 1.0 / 3;
        System.out.println(d);
        System.out.println(0.1 + 0.2);
        System.out.println(1e10);
        System.out.println(1e-5);
        System.out.println(100.0);
        System.out.println(-0.0);
        float f = 1.1f;
        System.out.println(f * 3);
        System.out.println(f + 1.0);
        System.out.println(5 / 2.0);
        System.out.println(7.5 % 2);
        System.out.println((int) 3.99);
        System.out.println((int) -3.99);
        System.out.println((long) 1e19);
        System.out.println((int) Double.NaN);
        System.out.println((byte) 200);
        System.out.println((char) 66);
        System.out.println((short) 70000);
        System.out.println((float) 0.1);
        double nan = 0.0 / 0;
        System.out.println(nan == nan);
        System.out.println(nan != nan);
        System.out.println(nan < 1);
        System.out.println(nan > 1);
        System.out.println(1.0 / 0);
        double x = 2;
        x += 0.5;
        x *= 2;
        System.out.println(x);
        x++;
        System.out.println(x);
        int i = 'A' + 1;
        System.out.println(i);
        long big = Integer.MAX_VALUE;
        big += 1;
        System.out.println(big);
        System.out.println(3 + 4L);
        System.out.println(3 * 1.5f);
    }
}
