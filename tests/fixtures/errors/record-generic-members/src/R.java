record R(int x) {
    <T extends T> R {}
}
enum E { A; <T extends T> E() {} }
record Q(int x) { <T extends T> Q(int x) { this.x = x; } }
interface I { <U extends U> void m(); }
record P(int x) { <T> P { } }
record S(int x) { public <T> int x() { return x; } }
record U(int x) { public int x() throws Exception { return x; } }
record V(int x) { public <T> int x() throws Exception { return x; } }
record W(int x) { public static int x() { return 0; } }
