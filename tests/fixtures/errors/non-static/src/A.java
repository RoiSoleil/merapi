public class A {
    int field;
    void inst() {}
    static void m() {
        field = 1;
        inst();
        this.inst();
    }
}
