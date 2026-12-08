public class X {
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
        }
        if (o instanceof String) {
            System.out.println(new B().getClass().getSuperclass().getName());
        }
    }

    public static void main(String[] args) {
        new X("start");
    }
}
