import java.util.List;

class Main {
    <T extends int> void a() { }
    <T extends double & Runnable> void b(List<? extends T> l) { l.get(0).run(); }
    <T extends Object & int> void c() { }
    <T extends int[]> void d() { }
    class A<T extends int> { }
    class B<T extends String[]> { }
}
