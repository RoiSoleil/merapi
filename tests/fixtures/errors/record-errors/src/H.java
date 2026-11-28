public class H {
    record A(int x) {
    }
    public record B(int x) {
        B(int x) { this.x = x; }
        int x() { return x; }
    }
    record C(String s) {
        public long s() { return 0; }
    }
    record D(int v) {
        public D {
            this.v = v;
        }
    }
    record E(int a, int b) {
        E(int b, int a) { this.a = a; this.b = b; }
    }
}
