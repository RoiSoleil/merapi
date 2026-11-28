public class Q {
    private void p() { }
    private int f;
    static class S extends Q {
        void m(S s) { s.p(); int g = s.f; p(); }
    }
}
