class Other {
    private int secret;
    private static void hidden() {}
}

public class A {
    void m(Other o) {
        int x = o.secret;
        Other.hidden();
    }
}
