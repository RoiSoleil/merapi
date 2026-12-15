import java.util.function.IntSupplier;

public class Main {
    static final int X = 1;
    static final String S = "s";
    final int k = 3;
    final String t = "t";

    class Inner {
        int f() { return k; }
        String g() { return t + k; }
        IntSupplier h() { return () -> k; }
        class Deep { String d() { return t + k; } }
    }

    static class Mid {
        static final int Y = 2;
        static class In {
            IntSupplier s() { return () -> X; }
            int t() { return Y; }
            String c() { return S + "x"; }
        }
        static class Dead {
            Object a() {
                final boolean d = false;
                if (d) {
                    int x = X;
                    Runnable r = () -> new Object() { }.hashCode();
                }
                return null;
            }
        }
    }

    public static void main(String[] args) {
        Main m = new Main();
        Main.Inner i = m.new Inner();
        Mid.In in = new Mid.In();
        System.out.println(i.f() + i.g() + i.h().getAsInt() + i.new Deep().d() + in.s().getAsInt()
            + in.t() + in.c() + new Mid.Dead().a());
    }
}
