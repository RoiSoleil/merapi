package p;

import java.util.function.IntSupplier;

public class Main {
    enum Op implements IntSupplier {
        ONE(1) {
            @Override
            public int getAsInt() {
                return value;
            }
        },
        TWO(new Object() { }) {
            private int local = 2;

            @Override
            public int getAsInt() {
                var n = new Object() { int get() { return local; } };
                return n.get();
            }
        },
        THREE;

        protected int value;

        private Op(int value) {
            this.value = value;
        }

        private Op(Object o) {
            IntSupplier s = () -> 5;
            value = s.getAsInt();
        }

        Op() {
        }

        public int getAsInt() {
            return 3;
        }
    }

    static class Base {
        Base() {
            super();
        }
    }

    static class Derived extends Base {
        Derived() {
        }

        Derived(int i) {
            { System.out.println(i); }
        }
    }

    public static void main(String[] args) {
        for (Op op : Op.values()) {
            System.out.println(op + " " + op.getAsInt());
        }
        new Derived(4);
    }
}
