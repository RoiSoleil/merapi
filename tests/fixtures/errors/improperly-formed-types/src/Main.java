public class Main<T> {
    class Inner<U> {}

    class Plain {}

    Main<String>.Inner a;
    Main.Inner<String> b;
    Main<String>.Plain c;
    Main.Plain d;

    void m() {
        Main.Inner<String> e = null;
        Main<String>.Inner<String> f = new Main.Inner<>();
    }
}
