class Main {
    static final int A;
    static final int B;
    static final int C;

    static {
        new Object() {
            int read = A;

            {
                int again = B;
            }

            void later() {
                System.out.println(C + Main.C);
            }
        };
        A = 1;
        B = 2;
        C = 3;
        new Object() {
            int read = A + B;
        };
    }
}
