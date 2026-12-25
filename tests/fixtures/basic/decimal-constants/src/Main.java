public class Main {
    static final float F = 2147483648f;
    static final double T = 1.0 / (1 << 25);
    static final String S = "" + F + ' ' + 2.0E-3 + ' ' + T + ' ' + -T + ' ' + 26388279066624.062 + ' ' + 2e23 + ' ' + 1e23f;
    static String f(int x) { return "a" + F + x + 1.0E23 + x + T; }
    public static void main(String[] args) { System.out.println(S + f(3)); }
}
