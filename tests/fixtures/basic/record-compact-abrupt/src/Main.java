public class Main {
    record Always(String s) {
        static final RuntimeException EX = new RuntimeException("always");

        Always {
            throw EX;
        }
    }

    record Checked(int n, String label) {
        Checked {
            if (n < 0) {
                throw new IllegalArgumentException("negative " + n);
            }
            label = label.toUpperCase();
        }
    }

    record Switched(int kind) {
        Switched {
            switch (kind) {
                case 0 -> throw new IllegalStateException("zero");
                default -> kind = kind * 10;
            }
        }
    }

    public static void main(String[] args) {
        try {
            new Always("x");
        } catch (RuntimeException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(new Checked(3, "abc"));
        try {
            new Checked(-1, "x");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        System.out.println(new Switched(4));
        try {
            new Switched(0);
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
        record Local(String s) {
            Local {
                if (s == null) {
                    throw new NullPointerException("local");
                }
            }
        }
        System.out.println(new Local("y"));
        try {
            new Local(null);
        } catch (NullPointerException e) {
            System.out.println(e.getMessage());
        }
    }
}
