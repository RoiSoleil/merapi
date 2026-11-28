public class F {
    void m(int p) {
        int a = 1;
        a = 2;
        int c;
        Runnable r = new Runnable() {
            public void run() {
                System.out.println(a);
                System.out.println(c);
                p = 3;
            }
        };
        class Loc {
            void k() { System.out.println(a + p); }
        }
        int d = 0;
        d++;
        Object o = new Object() {
            int g() { return d; }
        };
    }
    class Inner {
        int f() {
            while (true) { }
            return 1;
        }
    }
}
