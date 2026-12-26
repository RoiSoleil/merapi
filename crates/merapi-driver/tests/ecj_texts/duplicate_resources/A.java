import java.io.IOException;
import java.io.Reader;

class A {
    final A a = null, b = null;
    final Reader x = null, y = null;
    static final Reader S = null;

    void m(Reader r) throws IOException {
        try (r; r) { }
        try (r; Reader q = r; q; r) { }
        try (r) { try (r) { } }
        try (x; this.x; x) { }
        try (a.x; a.y) { }
        try (a.x; b.x) { }
        try (this.a.x; this.b.x) { }
        try (A.S; S) { }
    }
}
