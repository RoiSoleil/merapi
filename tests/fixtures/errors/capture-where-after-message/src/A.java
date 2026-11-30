class Foo<T extends Foo<T>> {
    T get() { return null; }
}

class A {
    void m(Foo<?> f) {
        Object o = f.get()[0];
        String s = f.get();
    }
}
