public class Main {
    void foo() {
        class Local {}
        class Local {}
    }

    void bar() {
        class A {}
        {
            class A {}
        }
        Runnable r = () -> {
            class A {}
        };
        class B {
            void inner() {
                class A {}
            }
        }
        if (r != null) {
            interface A {}
        }
    }

    void baz(int x) {
        switch (x) {
            case 0:
                class C {}
                break;
            default:
                class C {}
        }
        {
            class D {}
        }
        class D {}
    }
}
