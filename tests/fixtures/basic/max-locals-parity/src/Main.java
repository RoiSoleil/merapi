public class Main {
    void unusedLocal() { int x; }
    static void unusedLocalStatic() { int x; }
    void unusedWideLocal() { long x; double y; }
    void unusedWideParams(long a, double b) {}
    static void unusedWideParamsStatic(long a, double b) {}
    long unusedWideReturn(long a, double b) { return 0; }

    class InnerWithoutOuter {
        void m() {}
    }

    class InnerConstructors {
        InnerConstructors() {}
        InnerConstructors(long a, double b) {}
        void unusedWide(long a, double b) {}
    }

    static class Nested {
        Nested() {}
        void m() {}
    }

    public static void main(String[] args) {
        Main main = new Main();
        main.unusedLocal();
        unusedLocalStatic();
        main.unusedWideLocal();
        main.unusedWideParams(1L, 2.0);
        unusedWideParamsStatic(1L, 2.0);
        main.unusedWideReturn(1L, 2.0);
        Main.InnerWithoutOuter inner = main.new InnerWithoutOuter();
        inner.m();
        Main.InnerConstructors withArgs = main.new InnerConstructors(1L, 2.0);
        withArgs.unusedWide(1L, 2.0);
        main.new InnerConstructors();
        Nested nested = new Nested();
        nested.m();
        System.out.println("ok");
    }
}
