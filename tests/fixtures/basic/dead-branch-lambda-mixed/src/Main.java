class Main {
    class Inner {
        void test(int x) {
            if (false) {
                System.out.println(Main.this);
                Runnable r = () -> System.out.println(x);
            }
        }

        Object make() {
            return false ? choose(Main.this, () -> {}) : null;
        }

        Object choose(Object o, Runnable r) {
            return r;
        }
    }

    void run(int x, int y) {
        class Nested {
            void test() {
                if (false) {
                    Runnable r = () -> {
                        if (false) {
                            System.out.println(Main.this);
                            System.out.println(x);
                        }
                    };
                }
            }
        }

        class Capture {
            void test() {
                if (false) {
                    System.out.println(Main.this);
                    System.out.println(y);
                    Runnable r = () -> System.out.println(x);
                }
            }
        }
    }
}
