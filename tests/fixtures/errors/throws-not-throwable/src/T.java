public class T extends Exception {
    static void check() throws T { }
    <X extends String> void m() throws X { }
    void n() throws String { }
    class Inner { void k() throws T, Integer { } }
    void loc() {
        class L { void z() throws Object { } }
    }
}
