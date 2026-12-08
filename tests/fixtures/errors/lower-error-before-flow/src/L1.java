public class L1 {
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
        new L1().new A(1);
    }
}
