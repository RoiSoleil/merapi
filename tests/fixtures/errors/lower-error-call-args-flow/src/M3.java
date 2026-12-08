public class M3 {
    class A {
        void m(int i) {}

        A(int k) {
            Runnable r = new Runnable() {
                public void run() {
                    int y;
                    m(y);
                }
            };
            super();
        }
    }
}
