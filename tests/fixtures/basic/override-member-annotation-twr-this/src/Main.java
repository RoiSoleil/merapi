public class Main {
    @interface Override {
    }

    @Override
    public void notAnOverride() {
    }

    static class Res implements AutoCloseable {
        final String name;

        Res(String name) {
            this.name = name;
        }

        void use() {
            try (this) {
                System.out.println("use " + name);
            }
        }

        class Inner {
            void use() {
                try (Res.this) {
                    System.out.println("inner " + name);
                }
            }
        }

        @java.lang.Override
        public void close() {
            System.out.println("close " + name);
        }
    }

    public static void main(String[] args) {
        new Res("a").use();
        new Res("b").new Inner().use();
        new Main().notAnOverride();
    }
}
