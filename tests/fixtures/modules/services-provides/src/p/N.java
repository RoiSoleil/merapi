package p;

public class N {
    static class A implements S {
        public A() {
        }
    }

    private static class B implements S {
        public B() {
        }
    }

    protected static class C implements S {
        public C() {
        }
    }

    public class D implements S {
    }

    public static class F {
        public static S provider() {
            return null;
        }
    }

    public static class G {
        public static String provider() {
            return null;
        }
    }
}
