class A {
    static void h(String s) { }
    void m() {
        h((Object) null);
        A.h((Object) null);
    }
}
