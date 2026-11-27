public class A {
    static void f(int a, long b) {}
    static void f(long a, int b) {}
    void m() {
        f(1, 2);
    }
}
