import java.util.function.Supplier;

public class X {
    int f;
    static int s;
    static final int K = 3;

    void foo() {}

    static void bar() {}

    class Inner {
        Inner(int v) {
            Runnable r = new Runnable() {
                public void run() { foo(); f++; }
            };
            Runnable q = new Runnable() {
                public void run() { System.out.println("x"); }
            };
            Runnable t = new Runnable() {
                public void run() { System.out.println(v); }
            };
            Runnable u = new Runnable() {
                public void run() { bar(); }
            };
            Runnable w = new Runnable() {
                public void run() { System.out.println(K + s); }
            };
            Supplier<Object> l = () -> new Object() { int g = f; };
            class L1 {
                void m() { foo(); }
            }
            class L2 {
                void m() { System.out.println(v); }
            }
            new L1();
            Object o = new Object() { void m() { new L1(); new L2(); } };
            r.run();
        }
    }

    X(Object o) {
        class A {
            private A() {
            }
        }
        class B extends X {
            B() {
                super(new A() {
                });
            }

            B(long i) {
                super(new Object() {
                    void m(int z) { System.out.println(z); }
                });
            }
        }
        class C {
            C() {
                Object a = new A() {
                };
            }
        }
        if (o instanceof String) {
            System.out.println(new B().getClass().getSuperclass().getName());
            new C();
        }
    }

    X() {
    }

    public static void main(String[] args) {
        new X("start");
        X x = new X();
        x.new Inner(4);
    }
}
