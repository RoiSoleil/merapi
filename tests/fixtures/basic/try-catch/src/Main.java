import java.io.IOException;

public class Main {
    static int counter;

    static void thrower(int kind) throws IOException {
        switch (kind) {
            case 0:
                throw new IOException("io");
            case 1:
                throw new IllegalStateException("state");
            case 2:
                throw new ArithmeticException("arith");
            default:
                counter++;
        }
    }

    static String classify(int kind) {
        try {
            thrower(kind);
            return "none";
        } catch (IOException e) {
            return "io:" + e.getMessage();
        } catch (IllegalStateException | ArithmeticException e) {
            return "rt:" + e.getMessage();
        }
    }

    static int nested(int n) {
        int result = 0;
        try {
            try {
                if (n == 0) {
                    throw new RuntimeException("inner");
                }
                result = 10 / n;
            } catch (ArithmeticException e) {
                result = -1;
            }
        } catch (RuntimeException e) {
            result = -2;
        }
        return result;
    }

    static void rethrow(boolean checked) throws IOException {
        try {
            if (checked) {
                throw new IOException("checked");
            }
            throw new IllegalArgumentException("unchecked");
        } catch (Exception e) {
            System.out.println("rethrowing " + e.getClass().getName());
            throw e;
        }
    }

    static int loopWithCatch() {
        int sum = 0;
        for (int i = 0; i < 5; i++) {
            try {
                if (i % 2 == 0) {
                    throw new Exception("even " + i);
                }
                sum += i;
            } catch (Exception e) {
                if (i == 4) {
                    break;
                }
                continue;
            }
        }
        return sum;
    }

    public static void main(String[] args) {
        for (int k = 0; k < 4; k++) {
            System.out.println(classify(k));
        }
        System.out.println(counter);
        System.out.println(nested(0) + " " + nested(2) + " " + nested(5));
        try {
            rethrow(true);
        } catch (IOException e) {
            System.out.println("caught " + e.getMessage());
        }
        try {
            rethrow(false);
        } catch (IOException | RuntimeException e) {
            System.out.println("caught " + e.getMessage());
        }
        System.out.println(loopWithCatch());
        Object o = null;
        try {
            o.hashCode();
        } catch (NullPointerException e) {
            System.out.println("npe");
        }
        int[] a = new int[2];
        try {
            a[3] = 1;
        } catch (ArrayIndexOutOfBoundsException e) {
            System.out.println("aioobe");
        }
        try {
            Object s = "x";
            Integer i = (Integer) s;
            System.out.println(i);
        } catch (ClassCastException e) {
            System.out.println("cce");
        }
    }
}
