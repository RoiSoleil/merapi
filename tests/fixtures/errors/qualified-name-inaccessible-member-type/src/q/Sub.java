package q;

class Sub extends p.B {
    private static class Own {
        static void foo() {}
    }

    void m() {
        p.B.Prot.foo();
        Sub.Prot.foo();
        Prot.foo();
        p.B.I.InI.foo();
        Sub.Own.foo();
        Runnable r = p.B.Prot::foo;
        Object c = p.B.Prot.class;
    }

    static class Nested {
        void m() {
            Sub.Own.foo();
            p.B.Prot.foo();
        }
    }
}

class Other {
    void m() {
        p.B.Prot.foo();
        Sub.Prot.foo();
    }
}
