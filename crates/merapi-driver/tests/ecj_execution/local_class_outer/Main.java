public class Main {
    final String name;

    Main(String name) {
        this.name = name;
    }

    void run() {
        class Local {
            Local() {
                System.out.println(Main.this.name);
            }
        }
        class Sub extends Main {
            Sub() {
                super("sub");
            }

            void create() {
                new Local();
                Runnable r = Local::new;
                r.run();
                r = () -> new Local();
                r.run();
                new Local() {
                };
                class Inner extends Local {
                }
                new Inner();
                new Object() {
                    void in() {
                        new Local();
                    }
                }.in();
            }
        }
        new Sub().create();
        new Local();
        class Other {
            Other() {
                new Local();
            }
        }
        new Other();
    }

    public static void main(String[] args) {
        new Main("outer").run();
    }
}
