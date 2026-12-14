class Main {
    interface Ser extends java.io.Serializable {
        void run();
    }

    class Inner {
        void run(int x) {
            Runnable r = () -> {
                if (false) {
                    System.out.println(Main.this);
                    System.out.println(x);
                    Runnable q = () -> System.out.println(Main.this);
                }
            };
            r.run();
        }
    }

    void dead(int x) {
        Runnable a = () -> {
            if (false) {
                System.out.println(x);
            }
        };
        Runnable b = () -> System.out.println(false && x > 0);
        Runnable c = () -> System.out.println(true || x > 0);
        Runnable d = () -> System.out.println(false ? x : 0);
        Runnable e = () -> {
            if (true) {
            } else {
                System.out.println(x);
            }
        };
        a.run();
        b.run();
        c.run();
        d.run();
        e.run();
    }

    void mixed(int x, String y) {
        Runnable r = () -> {
            if (false) {
                System.out.println(y);
            }
            System.out.println(x);
        };
        r.run();
    }

    void guarded(int x) {
        Runnable r = () -> {
            if (false) {
                Object o = new Object() {};
                System.out.println(x);
                System.out.println(o);
            }
        };
        r.run();
    }

    void thisDead() {
        Runnable r = () -> {
            if (false) {
                System.out.println(this);
            }
        };
        r.run();
    }

    void serDead(int x) {
        Ser r = () -> {
            if (false) {
                System.out.println(x);
            }
        };
        r.run();
    }

    void switchDead(int x, String y) {
        Runnable r = () -> {
            int z = switch (x) {
                case 1 -> {
                    if (false) {
                        System.out.println(y);
                    }
                    yield 0;
                }
                default -> 1;
            };
            System.out.println(z);
        };
        r.run();
    }

    public static void main(String[] args) {
        Main main = new Main();
        main.dead(1);
        main.mixed(2, "y");
        main.guarded(3);
        main.thisDead();
        main.serDead(4);
        main.switchDead(1, "y");
        new Main().new Inner().run(5);
        System.out.println("ok");
    }
}
