class Parent { int A; static int Z; }
class Constants extends Parent {
    static int h;
    int g;
    enum Two { A, Z, g, B }
    enum Body { h { int g; }, i }
    void m() { int LOCAL = 1; enum Inner { LOCAL } }
    static class Nested { int g; }
}
