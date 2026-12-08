class O {
    static class S {
        S(O O.this) {}

        void m(S S.this) {}

        void n(S O.this) {}
    }

    static class T {
        T(T T.this) {}
    }

    class I {
        I(O O.this) {}

        I(O O.this, int x) {}

        I(O I.this, long x) {}

        void m(I I.this) {}

        void n(I O.this) {}

        void p(I this) {}
    }

    void m() {
        class L {
            L(O O.this) {}

            void q(L O.this) {}
        }
    }
}
