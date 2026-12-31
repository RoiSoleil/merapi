class A {
    void m() {
        try (int i = 0) {}
        try (Y [] i = null) {}
        try (Y i [] = null) {}
    }
}
class Y implements AutoCloseable { public void close() {} }
