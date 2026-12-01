class A<T> {
    public void m(T t) {}
}

interface J {
    void m(Object o);
}

abstract class C extends A<String> implements J {
    public void m(String s) {}
}

interface K<T> {
    void m(T t);
}

interface L extends K<String> {
    void m(String s);

    void m(Object o);
}

class B extends A<String> {
    public void m(Object o) {}

    public void m(String s) {}
}

class F<T> {
    void s(T t) {}

    static <U> void g(U u) {}
}

class G extends F<String> {
    static void s(Object o) {}
}

class H extends F<String> {
    static void g(Object o) {}
}
