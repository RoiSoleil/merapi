public class Main {
    String name() {
        return "outer";
    }

    void local() {
        class I2 {
            String get() {
                return name();
            }
        }
        class I3 extends Main {
            String name() {
                return "I3";
            }

            String viaNew() {
                return new I2().get();
            }

            String viaAnonymous() {
                return new I2() {}.get();
            }
        }
        System.out.println(new I3().viaNew());
        System.out.println(new I3().viaAnonymous());
    }

    class Inner extends Main {
        final String tag;

        Inner(String s) {
            this();
        }

        Inner() {
            tag = name();
        }

        String name() {
            return "inner";
        }
    }

    class M extends Main {
        String name() {
            return "M";
        }
    }

    class N extends M {
        N() {
            super();
        }

        String outerName() {
            return Main.this.name();
        }
    }

    public static void main(String[] args) {
        Main m = new Main();
        m.local();
        System.out.println(m.new Inner("x").tag);
        System.out.println(m.new N().outerName());
        System.out.println(m.new M() {}.name());
        final String arg = "arg";
        class LocalClass {
            String m() {
                return "LocalClass " + arg;
            }

            class SubClass extends LocalClass {
                String m() {
                    return "SubClass " + arg;
                }
            }

            class SubSubClass extends SubClass {
                String m() {
                    return "SubSubClass " + arg;
                }
            }
        }
        System.out.println(new LocalClass().new SubSubClass().m());
    }
}
