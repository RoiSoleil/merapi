enum E2 implements AutoCloseable {
    C {
        public void close() throws InterruptedException {}
    },
    D {
    };
    public void close() throws Exception {}
}
class Z { void m() throws Exception { try (AutoCloseable a = new AutoCloseable() { public void close() throws InterruptedException {} }) { a.hashCode(); } } }
