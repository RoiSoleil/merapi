class Outer {
    class A {
        void f() {}

        static void g() {}
    }

    class B extends A {
        static void f() {}

        void g() {}
    }

    static class SA {
        void f() {}
    }

    class SB extends SA {
        static void f() {}
    }

    class Mid {
        class In {
            void h() {}
        }
    }

    class Sub extends Mid {
        class In2 extends Mid.In {
            static void h() {}
        }
    }
}
