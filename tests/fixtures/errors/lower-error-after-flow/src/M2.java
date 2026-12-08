public class M2 {
    int f(boolean b) { if (b) return 1; }
    void g() { int x; x++; }
    class A {
        void m() {
            System.out.println("m");
        }

        A(int k) {
            Runnable r = new Runnable() {
                public void run() {
                    m();
                }
            };
            super();
            r.run();
        }
    }

    public static void main(String[] args) {
        new M2().new A(1);
    }
}
