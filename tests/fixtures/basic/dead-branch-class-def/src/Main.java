public class Main {
    static class Box {
        Box(Object value) {
        }
    }

    class Inner {
        void test() {
            if (false) {
                m(Main.this);
                Runnable r = () -> m(Main.this);
                new Box(new Object() {});
            }
        }
    }

    static void m(Object o) {
    }

    static String run() {
        if (false) {
            m(new Object() {
                int q;
            });
        }
        if (false) {
            class Local {
                int q;
            }
            m(new Local());
        }
        return "ok";
    }

    public static void main(String[] args) {
        System.out.println(run());
    }
}
