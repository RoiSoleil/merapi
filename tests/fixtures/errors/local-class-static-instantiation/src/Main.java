class Main {
    static void a() { class A { static { new A(); } static A f() { return new A(); } static A g = new A(); } }
    void b() { class A { static { new A(); } static A f() { return new A(); } } }
    void c() { int k = 1; class A { int z = k; static { new A(); } } record R(int i) { static Object o = new A(); } }
}
