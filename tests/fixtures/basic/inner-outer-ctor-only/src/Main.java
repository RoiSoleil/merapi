public class Main {
    double[] data = {3, 1, 2};
    static final boolean LOG = false;

    class Seg {
        Seg(int ix) {
            double x = data[ix];
        }

        boolean live() {
            return data.length > 0;
        }
    }

    class CtorOnly {
        CtorOnly() {
            int n = data.length;
            Seg s = new Seg(0);
        }

        void work() {}
    }

    class DeadOnly {
        DeadOnly() {}

        void work() {
            if (LOG) System.out.println(Main.this);
        }
    }

    class CtorAndDead {
        CtorAndDead() {
            int n = data.length;
        }

        void work() {
            if (LOG) System.out.println(Main.this);
        }
    }

    class Live {
        Live() {}

        void work() {
            System.out.println(data.length);
        }
    }

    public static void main(String[] args) {
        Main m = new Main();
        m.new CtorOnly();
        m.new DeadOnly().work();
        m.new CtorAndDead().work();
        m.new Live().work();
        System.out.println(m.new Seg(1).live());
    }
}
