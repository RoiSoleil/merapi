package null_loops;
public class Main {
    static final boolean T = true;
    static void r(Runnable r) {
        try { r.run(); System.out.print("ok "); }
        catch (Throwable t) { System.out.print(t.getClass().getSimpleName() + " "); }
    }
    public static void main(String[] args) {
        r(() -> { for (int q : T ? null : new int[]{ 1 }) System.out.print(q); });
        r(() -> { for (int q : !T ? new int[]{ 1 } : null) System.out.print(q); });
        r(() -> { for (long q : T ? null : new long[]{ 1L }) System.out.print(q); });
        r(() -> { for (long q : !T ? new long[]{ 1L } : null) System.out.print(q); });
        r(() -> { for (byte q : T ? null : new byte[]{ 1 }) System.out.print(q); });
        r(() -> { for (byte q : !T ? new byte[]{ 1 } : null) System.out.print(q); });
        r(() -> { for (short q : T ? null : new short[]{ 1 }) System.out.print(q); });
        r(() -> { for (short q : !T ? new short[]{ 1 } : null) System.out.print(q); });
        r(() -> { for (char q : T ? null : new char[]{ 'a' }) System.out.print(q); });
        r(() -> { for (char q : !T ? new char[]{ 'a' } : null) System.out.print(q); });
        r(() -> { for (float q : T ? null : new float[]{ 1f }) System.out.print(q); });
        r(() -> { for (float q : !T ? new float[]{ 1f } : null) System.out.print(q); });
        r(() -> { for (double q : T ? null : new double[]{ 1d }) System.out.print(q); });
        r(() -> { for (double q : !T ? new double[]{ 1d } : null) System.out.print(q); });
        r(() -> { for (boolean q : T ? null : new boolean[]{ true }) System.out.print(q); });
        r(() -> { for (boolean q : !T ? new boolean[]{ true } : null) System.out.print(q); });
        r(() -> { for (String q : T ? null : new String[]{ "a" }) System.out.print(q); });
        r(() -> { for (String q : !T ? new String[]{ "a" } : null) System.out.print(q); });
        r(() -> { for (int[] q : T ? null : new int[][]{ { 1 } }) System.out.print(q); });
        r(() -> { for (int[] q : !T ? new int[][]{ { 1 } } : null) System.out.print(q); });
        r(() -> { for (Object q : T ? null : new Object[]{ 1 }) System.out.print(q); });
        r(() -> { for (Object q : !T ? new Object[]{ 1 } : null) System.out.print(q); });
        String s = args.length + "";
        System.out.print("v" + (T ? null : s) + (T ? (!T ? s : null) : s) + ((T ? null : s) == null) + (s != (T ? null : s)));
    }
}
