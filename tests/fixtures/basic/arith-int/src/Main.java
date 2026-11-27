public class Main {
    static int sq(int x) { return x * x; }
    public static void main(String[] args) {
        int a = 17, b = 5;
        System.out.println(a + b);
        System.out.println(a - b);
        System.out.println(a * b);
        System.out.println(a / b);
        System.out.println(a % b);
        System.out.println(-a / b);
        System.out.println(-a % b);
        System.out.println(a << 3);
        System.out.println(-a >> 2);
        System.out.println(-a >>> 28);
        System.out.println(a & b);
        System.out.println(a | b);
        System.out.println(a ^ b);
        System.out.println(~a);
        int max = Integer.MAX_VALUE;
        System.out.println(max + 1);
        System.out.println(sq(46341));
        int c = 10;
        c += 5; System.out.println(c);
        c -= 3; System.out.println(c);
        c *= 2; System.out.println(c);
        c /= 7; System.out.println(c);
        c %= 2; System.out.println(c);
        c <<= 4; System.out.println(c);
        c >>= 1; System.out.println(c);
        c |= 3; System.out.println(c);
        c &= 6; System.out.println(c);
        c ^= 5; System.out.println(c);
        c += 100000; System.out.println(c);
        int i = 0;
        System.out.println(i++);
        System.out.println(i);
        System.out.println(++i);
        System.out.println(i--);
        System.out.println(--i);
        int j = i++ + ++i;
        System.out.println(j);
        byte by = 120;
        by += 10;
        System.out.println(by);
        by++;
        System.out.println(by);
        short sh = 32767;
        sh++;
        System.out.println(sh);
        char ch = 'a';
        ch++;
        System.out.println(ch);
        ch += 2;
        System.out.println(ch);
        System.out.println(1 << 33);
        System.out.println(-7 / 2);
    }
}
