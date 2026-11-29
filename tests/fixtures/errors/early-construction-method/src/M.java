public class M {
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
        new M().new A(1);
    }
}
