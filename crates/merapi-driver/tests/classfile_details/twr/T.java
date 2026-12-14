package twr;
class T {
    void m() {
        try (java.io.Closeable h = null) {} catch (Exception x) {}
    }
    void n(String[] a) {
        for (String g : a) {}
        try { System.out.println(); } catch (RuntimeException x) {}
    }
}
