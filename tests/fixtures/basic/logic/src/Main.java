public class Main {
    static int calls = 0;
    static boolean t(String s) { calls++; System.out.print(s); return true; }
    static boolean f(String s) { calls++; System.out.print(s); return false; }
    public static void main(String[] args) {
        System.out.println(t("a") && f("b"));
        System.out.println(f("c") && t("d"));
        System.out.println(t("e") || f("f"));
        System.out.println(f("g") || t("h"));
        System.out.println(f("i") | t("j"));
        System.out.println(t("k") & f("l"));
        System.out.println(t("m") ^ t("n"));
        System.out.println(calls);
        int x = 5;
        boolean inRange = x > 0 && x < 10;
        System.out.println(inRange);
        boolean b = !inRange || x == 5;
        System.out.println(b);
        String s = x > 3 ? "big" : "small";
        System.out.println(s);
        int y = x % 2 == 0 ? x / 2 : 3 * x + 1;
        System.out.println(y);
        System.out.println(x > 2 ? x > 4 ? "gt4" : "gt2" : "le2");
        long z = x > 0 ? 1 : 2L;
        System.out.println(z);
        double q = x < 0 ? 1 : 2.5;
        System.out.println(q);
        Object o = x > 0 ? "str" : null;
        System.out.println(o);
        boolean neg = !(x != 5);
        System.out.println(neg);
        System.out.println(x == 5 == true);
        boolean a1 = true, a2 = false;
        a1 &= a2;
        a2 |= true;
        System.out.println(a1 + " " + a2);
        a1 ^= true;
        System.out.println(a1);
        if (x > 0 && (x < 3 || x > 4) && !(x == 6)) System.out.println("complex");
        int count = 0;
        while (count < 10 && (count % 7 != 6 || count == 0)) count++;
        System.out.println(count);
        System.out.println(5 & 3 | 8);
        String nil = null;
        System.out.println(nil == null ? "null" : nil);
        System.out.println(nil != null && nil.length() > 0);
    }
}
