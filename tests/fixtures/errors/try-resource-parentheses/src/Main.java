class Main {
    static class R implements AutoCloseable {
        public void close() {
        }
    }

    void m(R r) {
        try ((r)) {
        }
    }
}
