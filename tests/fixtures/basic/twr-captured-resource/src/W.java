public class W {
    static class Res implements AutoCloseable {
        final String name;

        Res(String name) {
            this.name = name;
        }

        @Override
        public void close() {
            System.out.println("close " + name);
        }
    }

    static Runnable anon(Res context) {
        return new Runnable() {
            @Override
            public void run() {
                try (context) {
                    System.out.println("anon body");
                }
            }
        };
    }

    static Runnable lambda(Res context) {
        return () -> {
            try (context) {
                System.out.println("lambda body");
            }
        };
    }

    public static void main(String[] args) {
        anon(new Res("a")).run();
        lambda(new Res("b")).run();
        Res local = new Res("c");
        class Local {
            void go() {
                try (local) {
                    System.out.println("local body");
                }
            }
        }
        new Local().go();
    }
}
