import java.io.IOException;
class A {
    final Y z = new Y();
    void m() {
        Y y1 = new Y();
        try (y1) {}
        try (this.z) {}
    }
}
class Y implements AutoCloseable { public void close() throws IOException {} }
