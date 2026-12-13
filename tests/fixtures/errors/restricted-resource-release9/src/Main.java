class Main {
    static class var implements AutoCloseable {
        public void close() {}
    }

    void test() {
        try (final var first = null; var second = null) {}
    }
}
