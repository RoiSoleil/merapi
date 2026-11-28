public class Ctor {
    static int f(String s) {
        switch (s) {
            case null: return 0;
            default: return 1;
        }
    }
    static class B { B(int x) {} }
    static class C extends B {
        C(int y) {
            int z = y + 1;
            super(z);
        }
        C() {
            return;
            super(1);
        }
    }
}
