import java.util.function.IntSupplier;

public class Main {
    static int compute(int n) {
        final int k = 3;
        final String s = "s" + k;
        final long big = 1L << 40;
        final Object boxed = 1;
        final int notConstant = n + 1;
        int effectively = 4;
        IntSupplier lambda = () -> k + effectively;
        class Local {
            int get() {
                return k * 2 + s.length();
            }
        }
        switch (n) {
            case k:
                return -1;
            default:
                return k + s.length() + (int) (big >> 40) + boxed.hashCode() + notConstant
                        + lambda.getAsInt() + new Local().get();
        }
    }

    public static void main(String[] args) {
        System.out.println(compute(1));
        System.out.println(compute(3));
    }
}
