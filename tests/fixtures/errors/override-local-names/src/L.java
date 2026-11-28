public class L {
    void m() {
        record Local(int i) {
            @Override public int i() { return i; }
            @Override public int j() { return i; }
        }
        class Loc {
            @Override public String foo() { return ""; }
            void bar() { int x = "s"; }
        }
        new Loc().baz();
    }
}
