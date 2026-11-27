public class Main {
    static int fib(int n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
    static int gcd(int a, int b) { return b == 0 ? a : gcd(b, a % b); }
    static long pow(long b, int e) {
        if (e == 0) return 1;
        long half = pow(b, e / 2);
        return e % 2 == 0 ? half * half : half * half * b;
    }
    static boolean even(int n) { return n == 0 || odd(n - 1); }
    static boolean odd(int n) { return n != 0 && even(n - 1); }
    static void hanoi(int n, char from, char to, char via, StringBuilder out) {
        if (n == 0) return;
        hanoi(n - 1, from, via, to, out);
        out.append(from).append(to).append(' ');
        hanoi(n - 1, via, to, from, out);
    }
    public static void main(String[] args) {
        for (int i = 0; i < 15; i++) System.out.print(fib(i) + " ");
        System.out.println();
        System.out.println(gcd(1071, 462));
        System.out.println(pow(3, 13));
        System.out.println(even(10) + " " + odd(7));
        StringBuilder sb = new StringBuilder();
        hanoi(3, 'A', 'C', 'B', sb);
        System.out.println(sb);
    }
}
