import java.io.*; import java.util.*; import java.util.function.*; import java.util.concurrent.Callable;
interface G1 { <T> T read() throws IOException, InterruptedException; <T> T read(int i); }
interface G2 { Object read() throws FileNotFoundException, Other; }
class Other extends Exception { }
interface GA extends G1, G2 { } interface GB extends G2, G1 { }
interface P1<X extends Exception> { <T> List<T> all(T t) throws X; void all(String a, int b); }
interface P2 { <U> Collection<U> all(U t) throws IOException; }
interface PA extends P1<FileNotFoundException>, P2 { } interface PB<E extends Exception> extends P2, P1<E> { }
interface Q1 { <X extends Exception> void run(Supplier<X> s) throws X; <X extends Exception> void run(int i); }
interface Q2 { <Y extends Exception> void run(Supplier<Y> s) throws Y; }
interface QA extends Q1, Q2 { }
class Main {
    void a(GA g) { Object o = g.read(); }
    void b(GB g) throws FileNotFoundException { Object o = g.read(); }
    void c(PA p) { List<String> l = p.all("x"); }
    void d(PB<FileNotFoundException> p) throws FileNotFoundException { Object l = p.all("x"); }
    void d2(PB<Other> p) { Object l = p.all("x"); }
    void e(QA q) { q.run(() -> new IOException()); }
    void f(QA q) throws IOException { q.run(() -> new IOException()); }
    void g(QA q) { q.run(() -> new RuntimeException()); }
    <Z extends G1 & G2> void h(Z z) { Object o = z.read(); }
    <Z extends G1 & G2> void i(Z z) throws FileNotFoundException { Object o = z.read(); }
    void j(GA g) { Callable<Object> k = g::read; }
    void k(G1 g) { Object o = g.read(); }
}
