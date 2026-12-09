package p;

class O<T> {
    class In {
        void f(T t) {}
        void f(String s) {}
    }
}

class X extends O<String>.In {
    X(O<String> o) {
        o.super();
    }
}
