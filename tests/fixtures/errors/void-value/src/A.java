public class A {
    static void nothing() {}
    void m() {
        int x = nothing();
        System.out.println(nothing());
        String s = "a" + nothing();
    }
}
