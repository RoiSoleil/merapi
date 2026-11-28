import java.util.Map;
public class Outer {
    private int x = 3;
    private static int sx() { return 1; }
    class Inner {
        int y;
        Inner(int y) { this.y = y; }
        int g() { return x + y + sx(); }
        class Deep { int h() { return x + y + Outer.this.x; } }
    }
    static class Nested { private int p = 9; }
    interface I { int f(); }
    int m(final int a, String s) {
        int b = a + 1;
        class Local implements I {
            int k;
            Local(int k) { this.k = k; }
            public int f() { return a + b + k + x + s.length(); }
        }
        I anon = new I() { public int f() { return b + x; } };
        Object o = new Object() { };
        return new Local(2).f() + anon.f() + new Nested().p;
    }
    static void st() {
        Runnable r = new Runnable() { public void run() { System.out.println("st"); } };
        r.run();
    }
    public static void main(String[] args) {
        Outer o = new Outer();
        Outer.Inner i = o.new Inner(4);
        Outer.Inner.Deep d = i.new Deep();
        System.out.println(i.g() + " " + d.h() + " " + o.m(1, "ab"));
        st();
        Map.Entry<String, String> e = null;
        System.out.println(e);
    }
}
