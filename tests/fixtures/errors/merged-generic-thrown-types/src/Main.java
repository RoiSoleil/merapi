import java.io.IOException;

interface R1 { <E extends Exception> void of(Class<E> c) throws E; }
interface R2 { <E extends Exception> void of(Class<E> c) throws E; }
interface S0 { <E extends Exception> void of(Class<E> c) throws E; }
interface S1 extends S0 { <E extends Exception> void of(Class<E> c) throws IOException; }
interface S01 extends S0, S1 { }
interface S10 extends S1, S0 { }
interface V0<V extends Exception> { Object get() throws V; }
interface V1<V extends Exception> extends V0<V> { Object get() throws IOException; }
interface V2 { Object get() throws IOException; }

class Main {
    <Z extends R1 & R2> void a(Z z) { z.of(IOException.class); }
    <Z extends R1 & R2> void b(Z z) { try { z.of(IOException.class); } catch (IOException e) { } }
    void c(S01 s) { s.of(RuntimeException.class); }
    void d(S10 s) { s.of(RuntimeException.class); }
    void e(S01 s) { try { s.of(RuntimeException.class); } catch (IOException e) { } }
    <Z extends S1 & S0> void f(Z s) { s.of(RuntimeException.class); }
    <Z extends V2 & V0<InterruptedException> & V1<InterruptedException>> void g(Z z) { z.get(); }
    <Z extends V2 & V1<InterruptedException> & V0<InterruptedException>> void h(Z z) { z.get(); }
}
