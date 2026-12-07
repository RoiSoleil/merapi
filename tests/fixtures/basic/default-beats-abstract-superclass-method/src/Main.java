public class Main {
    interface A {
        default String m() {
            return "default";
        }
    }

    abstract static class B {
        public abstract Object m();
    }

    abstract static class C extends B implements A {
        int test() {
            return m().length();
        }
    }

    static class D extends C {
        public String m() {
            return "concrete";
        }
    }

    public static void main(String[] args) {
        System.out.println(new D().test());
    }
}
