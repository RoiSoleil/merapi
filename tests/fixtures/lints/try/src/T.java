import java.io.Closeable;
import java.io.IOException;
import java.io.StringReader;

class T {
    static class Res implements AutoCloseable {
        public void close() throws Exception {
        }
    }

    static class Quiet implements AutoCloseable {
        public void close() {
        }
    }

    static class Interrupting implements AutoCloseable {
        public void close() throws InterruptedException {
        }
    }

    static class Inherits extends Res {
    }

    interface Handle extends AutoCloseable {
    }

    static class Io implements Closeable {
        public void close() throws IOException {
        }
    }

    void use() throws Exception {
        try (Res r = new Res()) {
            System.out.println(r);
        }
        try (Quiet q = new Quiet()) {
        }
        try (Quiet q = new Quiet(); Quiet _ = new Quiet()) {
            q.close();
        }
        try (Inherits i = new Inherits()) {
            i.hashCode();
        }
        try (Handle h = () -> { }) {
            Runnable run = () -> System.out.println(h);
        }
        try (Io io = new Io(); StringReader sr = new StringReader("x")) {
            sr.read();
        }
        Quiet outer = new Quiet();
        try (outer) {
        }
    }

    @SuppressWarnings("try")
    void quiet() throws Exception {
        try (Res r = new Res()) {
        }
    }
}
