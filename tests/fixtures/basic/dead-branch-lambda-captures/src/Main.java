class Main {
    class Constructed {
        Constructed() {
            if (false) {
                Runnable r = () -> System.out.println(Main.this);
            }
        }
    }

    class Inner {
        void test() {
            if (false) {
                Runnable r = () -> System.out.println(Main.this);
            }
        }

        Runnable make() {
            return true ? null : () -> System.out.println(Main.this);
        }

        boolean and() {
            return false && ((Runnable) () -> System.out.println(Main.this)) != null;
        }

        boolean or() {
            return true || ((Runnable) () -> System.out.println(Main.this)) != null;
        }
    }

    static void run(int x) {
        class Capture {
            void test() {
                if (true) {
                    return;
                } else {
                    Runnable r = () -> System.out.println(x);
                }
            }
        }
    }
}
