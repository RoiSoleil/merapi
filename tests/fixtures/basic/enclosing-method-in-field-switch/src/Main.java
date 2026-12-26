public class Main {
    static int a = switch (1) {
        default -> {
            enum E { A }
            record R() {}
            interface I {}
            class C {}
            show(E.class, R.class, I.class, C.class);
            yield 1;
        }
    };
    int b = switch (1) {
        default -> {
            enum E2 { A }
            class C2 {}
            show(E2.class, C2.class);
            yield 1;
        }
    };
    static Runnable c = () -> {
        class C3 {}
        show(C3.class);
    };

    static {
        int q = switch (1) {
            default -> {
                class C4 {}
                show(C4.class);
                yield 1;
            }
        };
    }

    static void show(Class<?>... classes) {
        for (Class<?> c : classes) System.out.println(c.getName());
    }

    enum Y {
        A(switch (1) {
            default -> {
                class C5 {}
                show(C5.class);
                yield 1;
            }
        });

        Y(int i) {}
    }

    public static void main(String[] args) {
        new Main();
        c.run();
        System.out.println(Y.A);
    }
}
