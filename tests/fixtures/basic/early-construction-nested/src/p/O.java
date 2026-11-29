package p;

import java.util.function.Supplier;

public class O {
    String n = "o";

    O() {
    }

    O(String s) {
        n = s;
    }

    static class Base {
        final String text;

        Base(String text) {
            this.text = text;
        }
    }

    class A extends Base {
        A() {
            class L {
                final String v;

                L() {
                    class M {
                        String get() {
                            return "m " + n;
                        }
                    }
                    String t = new M().get();
                    v = t;
                    super();
                }
            }
            super(new L().v);
        }

        A(int k) {
            class Local {
                String name() {
                    return "local " + n + k;
                }
            }
            class L2 extends Local {
                String name() {
                    return "l2 " + super.name();
                }
            }
            Local anon = new Local() {
                String name() {
                    return "anon " + super.name();
                }
            };
            super(anon.name() + " " + new L2().name());
        }

        A(char c) {
            super(new Object() {
                class N {
                    String g() {
                        return "n " + n + c;
                    }
                }

                public String toString() {
                    return new N().g();
                }
            }.toString());
        }

        A(boolean b) {
            super(choose(b ? 1 : 2) ? "yes" : "no");
        }
    }

    class Inner extends O {
        Inner() {
            super(new Object() {
                public String toString() {
                    return "inner";
                }
            }.toString() + new Object() {
            }.getClass().getSimpleName().length());
        }
    }

    static boolean choose(int k) {
        int r = 0;
        if (switch (k) {
            case 1 -> {
                int a = k * 3;
                long w = a;
                yield w > 2;
            }
            default -> {
                double d = k;
                yield d < 0;
            }
        }) {
            String s = "t";
            r = s.length();
        }
        int after = r + 1;
        return after > 1;
    }

    public static void main(String[] args) {
        O o = new O();
        System.out.println(o.new A().text);
        System.out.println(o.new A(3).text);
        System.out.println(o.new A('z').text);
        System.out.println(o.new A(true).text + " " + o.new A(false).text);
        System.out.println(o.new Inner().n);
    }
}
