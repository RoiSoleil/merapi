class Main {
    void m() throws Exception {
        try (var r = null) {
        }
        try (final var r = (null)) {
        }
    }
}
