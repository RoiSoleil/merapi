class Main {
    static <S extends Readable & AutoCloseable> void a(S s) throws Exception { try (S x = s) { x.read(null); } }
    static <S extends AutoCloseable> void b(S s) throws Exception { try (s) { } }
    static <S extends java.io.InputStream & Runnable> void c(S s) throws Exception { try (s) { s.run(); } }
    static <S extends java.util.List<String> & AutoCloseable> void d(S s) throws Exception { try (var y = s; S z = y) { y.size(); } }
    static <S extends Object & AutoCloseable> void e(S s) throws Exception { try (s) { } }
    static <S extends Readable & java.io.Closeable> void f(S s) throws java.io.IOException { try (s) { return; } }
    static <S extends Runnable & Quiet> void g(S s) { try (s) { } try (S t = null) { t.run(); } }
    interface Quiet extends AutoCloseable { void close(); }
    static class R implements Runnable, Quiet, Readable { public void run() { System.out.println("run"); } public void close() { System.out.println("close"); } public int read(java.nio.CharBuffer b) { return 1; } }
    public static void main(String[] args) throws Exception { a(new R()); b(new R()); e(new R()); try { g(new R()); } catch (NullPointerException e) { System.out.println("npe"); } }
}
