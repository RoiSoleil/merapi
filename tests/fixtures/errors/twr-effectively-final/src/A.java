public class A {
    AutoCloseable field;
    final AutoCloseable finalField = null;
    static AutoCloseable sfield;

    void m(AutoCloseable p, AutoCloseable q) throws Exception {
        AutoCloseable a = null;
        a = null;
        try (a) {
        }
        AutoCloseable b;
        b = null;
        try (b) {
        }
        try (p) {
        }
        q = null;
        try (q) {
        }
        try (field) {
        }
        try (finalField) {
        }
        try (sfield) {
        }
        AutoCloseable c = null;
        try (c) {
        }
        c.close();
        AutoCloseable d = null;
        d.close();
        try (d) {
        }
        d = null;
    }
}
