public class A {
    void m() {}
    void m() throws String {}
    A() {}
    A() throws Integer {}
}
class Foo {
    interface Sup<R, E extends Throwable> { R get() throws E; }
    static <R, E extends Throwable> R call(Sup<R, E> s) throws E { return s.get(); }
    <X extends Exception> Foo() throws X {}
    void use() {
        Foo f = call(Foo::new);
    }
    void loc() {
        class $1 { int x = "s"; }
        class $Foo { int y = "t"; }
        class A$B { int z = "u"; }
        new $1().q();
        new $Foo().q();
        new A$B().q();
    }
}
