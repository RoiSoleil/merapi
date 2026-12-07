public class Main {
    interface I {
        default int f() {
            final int k = 0x80;
            assert (k == java.lang.reflect.Modifier.TRANSIENT);
            return k;
        }
    }

    static int g(int x) {
        assert true : "never";
        assert 1 < 2;
        return x;
    }

    public static void main(String[] args) {
        System.out.println(new I() {}.f() + g(1));
    }
}
