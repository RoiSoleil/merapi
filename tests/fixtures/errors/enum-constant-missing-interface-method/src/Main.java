interface I {
    void g();
}

interface J<T> {
    T k(T t);

    default void d() {}
}

enum E1 implements I {
    A {}
}

enum E2 implements J<String> {
    A {
        public String k(String s) {
            return s;
        }
    },
    B {
        public Object k(Object o) {
            return o;
        }
    }
}

enum E3 implements Runnable, I {
    A {
        public void run() {}
    },
    B {
        public void run() {}

        public void g() {}
    }
}

enum E4 implements I {
    A {};

    public void g() {}
}
