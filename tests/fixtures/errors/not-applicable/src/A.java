public class A {
    static void one(int x) {}
    static void two(int x) {}
    static void two(int x, int y) {}
    void m() {
        one("s");
        one(1, 2);
        two("s");
        Math.max("a", "b");
        new A(5);
    }
}
