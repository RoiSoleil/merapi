package p;

import java.util.function.Supplier;

public class B {
    String name = "outer";

    interface F {
        Runnable make(String s);
    }

    static class Base {
        final Supplier<String> s;

        Base(Supplier<String> s) {
            this.s = s;
        }
    }

    static class StaticSub extends Base {
        final F f;

        StaticSub(String x) {
            super(new Supplier<String>() {
                public String get() {
                    return "static " + x;
                }
            });
            f = s -> new Runnable() {
                public void run() {
                    System.out.println("run " + s + " " + x);
                }
            };
        }

        StaticSub() {
            this(new Object() {
                public String toString() {
                    return "this-call";
                }
            }.toString());
        }
    }

    class Inner extends Base {
        Inner() {
            super(new Supplier<String>() {
                public String get() {
                    return "anon " + name;
                }
            });
        }

        Inner(int k) {
            super(() -> new Object() {
                public String toString() {
                    return "lambda " + name + k;
                }
            }.toString());
        }

        Inner(long k) {
            super(() -> "direct " + name + k);
        }

        Inner(String x) {
            class Local implements Supplier<String> {
                public String get() {
                    return "local " + x + " " + name;
                }
            }
            Supplier<String> l = new Local();
            super(l);
        }

        Inner(char c) {
            Supplier<String> early = new Supplier<String>() {
                public String get() {
                    return "prologue " + c + " " + name;
                }
            };
            super(early);
        }

        String late() {
            return new Object() {
                public String toString() {
                    return "late " + name + " " + s.get();
                }
            }.toString();
        }
    }

    public static void main(String[] args) {
        B b = new B();
        System.out.println(new StaticSub("a").s.get());
        new StaticSub("b").f.make("ok").run();
        System.out.println(new StaticSub().s.get());
        System.out.println(b.new Inner().s.get());
        System.out.println(b.new Inner(2).s.get());
        System.out.println(b.new Inner(3L).s.get());
        System.out.println(b.new Inner("x").s.get());
        System.out.println(b.new Inner('c').s.get());
        System.out.println(b.new Inner().late());
    }
}
