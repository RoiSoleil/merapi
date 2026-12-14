package lvranges;
class T {
    void a() throws Exception {
        try (java.io.Closeable h = null) {}
        System.out.println();
    }
    void b() {
        try (java.io.Closeable h = null) {} catch (Exception x) {}
    }
    void c() {
        try (java.io.Closeable h = null) { System.out.println(); } catch (Exception x) {}
    }
    void d() {
        try { try (java.io.Closeable h = null) {} } catch (Exception x) {}
    }
    void e(Object o) {
        try { if (o != null) { String s = ""; System.out.println(s); } } catch (Exception x) {}
    }
}
