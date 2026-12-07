public class EC {
    int f;
    static int s;
    EC(int k) {
        int a = EC.this.f;
        int b = this.f;
        int c = EC.this.s;
        Object o = new Object() {
            int y = EC.this.f;
            void m() { int z = EC.this.f; }
        };
        super();
    }
}
