class ThrowingAccess<E extends Exception> {
    static class In {
        private static void w(Appendable a) throws java.io.IOException, IllegalStateException { a.append('c'); }
        private In() throws InterruptedException { }
    }
    private <X extends Error> void g() throws E, X { }
    protected Object clone() throws CloneNotSupportedException { return null; }
    void x(Appendable a) throws Exception {
        In.w(a);
        new In();
        new Object() {
            void q() throws Exception {
                g();
                ThrowingAccess.super.clone();
            }
        };
    }
}
