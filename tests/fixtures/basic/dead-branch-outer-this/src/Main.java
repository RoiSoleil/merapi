public class Main {
    static final boolean LOG = false;

    static class Outer {
        int value;

        Outer(int v) {
            value = v;
        }

        class Inner {
            int copied;

            Inner() {
                copied = value;
            }

            int get() {
                if (LOG) {
                    System.out.println(Outer.this);
                }
                Object chosen = LOG ? Outer.this : null;
                System.out.println(chosen);
                return copied;
            }
        }
    }

    public static void main(String[] args) {
        System.out.println(new Outer(7).new Inner().get());
    }
}
