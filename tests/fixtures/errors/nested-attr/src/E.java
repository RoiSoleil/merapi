public class E {
    int x;
    class Inner { }
    static class Nested {
        int f() { return x; }
        Object g() { return E.this; }
    }
    static void sm() {
        Inner i = new Inner();
    }
    void m() {
        int a = 1;
        a = 2;
        final int b = 3;
        int c;
        Runnable r = new Runnable() {
            public void run() {
                System.out.println(a);
                b = 4;
                System.out.println(c);
            }
        };
        Object o = new Nested().new Object();
        E e = this;
        Nested n = e.new Nested();
        Runnable q = new Runnable(5) { public void run() { } };
        Runnable w = new Runnable() { };
        class Loc {
            void k() { a++; }
        }
        Object s = String.this;
    }
}
