class L {
    L(String s) {}
    L(String s, int a) {}
}
class T extends L {
    T() { super(); }
    void f() { new L(); }
}
