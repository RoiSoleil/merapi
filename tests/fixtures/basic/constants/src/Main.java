public class Main {
    static final int A = 6;
    static final int B = A * 7;
    static final String S = "x" + B + 'c' + true + 1.5 + 2L + 1.0f;
    static final long L = 1L << 40;
    static final double D = 1 / 3.0;
    static final char C = 'A' + 2;
    static final boolean FLAG = A > 5 && !(B < 0);
    static final byte BY = 10;
    static final short SH = -5;
    static int counter = B + 1;
    final int inst = 99;
    static final String NUL = null;
    public static void main(String[] args) {
        System.out.println(A);
        System.out.println(B);
        System.out.println(S);
        System.out.println(L);
        System.out.println(D);
        System.out.println(C);
        System.out.println(FLAG);
        System.out.println(BY + SH);
        System.out.println(counter);
        System.out.println(new Main().inst);
        System.out.println(NUL);
        final int local = 3;
        byte b = local;
        System.out.println(b);
        System.out.println(Integer.MAX_VALUE);
        System.out.println(Long.MIN_VALUE);
        System.out.println(Math.PI);
        System.out.println(Character.MAX_VALUE + 0);
        System.out.println(FLAG ? "yes" : "no");
        System.out.println((5 > 3 ? 1 : 2) + 10);
        System.out.println("ab" == "a" + "b");
        System.out.println(0x7fffffff + 0x1);
        System.out.println(010 + 0b101);
        System.out.println(1_000_000);
        System.out.println(-2147483648);
        System.out.println(-9223372036854775808L);
        System.out.println('A');
        System.out.println("tab\tnewline\\n");
    }
}
