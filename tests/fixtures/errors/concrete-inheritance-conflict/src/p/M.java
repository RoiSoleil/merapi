package p;

class P<T> {
    void f(T t) {}
    void f(String s) {}
}

class PC extends P<String> {
}

class MA<T> {
    void f(String s) {}
    void g(Integer s) {}
}

class MB<T, U> extends MA<T> {
    void f(T t) {}
    void g(U u) {}
}

class MD extends MB<String, Integer> {
}

class G1<T> {
    <X> void h(X x, T t) {}
    <Y> void h(Y y, String s) {}
}

class G2 extends G1<String> {
}

class R1<T> {
    T r(String s) { return null; }
}

class R2<T> extends R1<T> {
    String r(T t) { return null; }
}

class R3 extends R2<String> {
}
