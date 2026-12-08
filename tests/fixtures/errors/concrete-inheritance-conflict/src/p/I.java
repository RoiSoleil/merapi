package p;

class A<T> {
    void f(String s) {}
    void g(T t) {}
    void h(Integer i) {}
}

class B<T> extends A<T> {
    void f(T t) {}
}

class C extends B<String> {
}

class D extends A<Integer> {
}

class E<T> extends B<T> {
}

class F extends B<Object> {
}

class G extends B<String> {
    void f(String s) {}
}
