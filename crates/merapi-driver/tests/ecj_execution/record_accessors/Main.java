public class Main {
    record R(int x) {
        public int x() {
            return 100 / x;
        }
    }

    static class Instance {
        final boolean b = new R(0) instanceof R(int i) && i > 0;
    }

    static class Static {
        static boolean b = new R(0) instanceof R(int i);
    }

    static class Working {
        static final boolean b = new R(5) instanceof R(int i) && i == 20;
        boolean c = new R(5) instanceof R(int i) && i == 20;
        int after = c ? 1 : 2;
    }

    static class Lambda {
        java.util.function.BooleanSupplier s = () -> new R(0) instanceof R(int i);
    }

    static void run(Runnable r) {
        try {
            r.run();
            System.out.println("no exception");
        } catch (ExceptionInInitializerError e) {
            System.out.println("initializer: " + e.getCause());
        } catch (Throwable t) {
            System.out.println(t);
        }
    }

    public static void main(String[] args) {
        run(Instance::new);
        run(() -> System.out.println(Static.b));
        run(() -> System.out.println(Working.b + " " + new Working().c + " " + new Working().after));
        run(() -> new Lambda().s.getAsBoolean());
    }
}
