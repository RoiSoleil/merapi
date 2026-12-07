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

    interface E {
        default Object m() {
            return null;
        }
    }

    abstract static class F {
        public abstract String m();
    }

    abstract static class G extends F implements E {
        int test() {
            return m().length();
        }
    }

    static class H extends G {
        public String m() {
            return "implemented";
        }
    }

    public static void main(String[] args) {
        System.out.println(new D().test());
        System.out.println(new H().test());
    }
}
