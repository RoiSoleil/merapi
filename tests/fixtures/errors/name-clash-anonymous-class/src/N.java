class A<T> {
    public void m(T t) {}
}

interface J {
    void m(Object o);
}

abstract class B extends A<String> implements J {}

class N {
    Object o = new B() {
        public void m(String s) {}
    };

    void f() {
        abstract class Local extends A<String> implements J {
            public void m(String s) {}
        }
    }
}
