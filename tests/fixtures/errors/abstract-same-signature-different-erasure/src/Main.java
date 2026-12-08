interface Box<T> {
    void f(T f);

    void f(String f);
}

class Main {
    void f(Box<String> x) {
        x.f("");
    }
}
