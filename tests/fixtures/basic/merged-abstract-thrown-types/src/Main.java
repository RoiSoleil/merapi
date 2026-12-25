import java.io.*;

class Main {
    public static void main(String[] args) throws Exception {
        C c = () -> "merged";
        new Refs().a(c);
        Object o = c.get();
        System.out.println(o);
    }
}
class BoE extends RuntimeException { }
interface Raw { <T> T readObject() throws BoE; }
interface Rd { <T> T readObject(String n) throws BoE; Raw rawReader(); }
interface Ex1 extends Rd, Raw, ObjectInput { }
interface Ex3 extends ObjectInput, Raw, Rd { }
interface Ex4 extends Raw, ObjectInput { Object readObjectDetached() throws BoE; }
class Calls {
    Object a(Ex1 r) { Object o = r.readObject(); return o; }
    Object c(Ex3 r) { Object o = r.readObject(); return o; }
    Object d(Ex4 r) { Object o = r.readObject(); return o; }
    void e(Ex1 r) { java.util.function.Function<String, Object> f = x -> { Object o = r.readObject(); return o; }; r.readObject(); }
}
interface A { Object get() throws IOException, InterruptedException; }
interface B { Object get() throws FileNotFoundException, CloneNotSupportedException; }
interface C extends A, B { }
class Refs {
    void a(C c) { try { c.get(); } catch (FileNotFoundException e) { } }
    <Z extends A & B> void b(Z c) { try { c.get(); } catch (FileNotFoundException e) { } }
}
interface N0 { void m() throws IOException; }
interface N1 { void m() throws IOException; }
interface N2 extends N1 { void m(); }
interface N102 extends N1, N0, N2 { }
interface N012 extends N0, N1, N2 { }
class Narrowed {
    void a(N102 n) { n.m(); }
    void b(N012 n) { n.m(); }
    <Z extends N1 & N0 & N2> void c(Z n) { n.m(); }
}
