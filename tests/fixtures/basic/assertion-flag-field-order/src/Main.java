public class Main {
    int outer = 1;

    class Inner {
        int a = 2;
        static int s = 3;

        int f(int x) {
            assert x > 0;
            return a + outer;
        }
    }

    static Runnable local(int cap) {
        class L implements Runnable {
            int b;

            public void run() {
                assert cap > 0;
                System.out.println(cap + b);
            }
        }
        return new L();
    }

    public static void main(String[] args) {
        System.out.println(new Main().new Inner().f(1));
        local(2).run();
    }
}
