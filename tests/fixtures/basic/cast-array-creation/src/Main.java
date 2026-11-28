import java.io.Serializable;

public class Main {
    static String kind(Object o) {
        return "object " + o.getClass().getSimpleName();
    }

    static String kind(byte[] b) {
        return "bytes " + b.length;
    }

    static String kind(Object[] a) {
        return "objects " + a.getClass().getSimpleName();
    }

    public static void main(String[] args) {
        System.out.println(kind((Object) new byte[0]));
        System.out.println(kind(new byte[2]));
        System.out.println(kind((Object) new int[] {1, 2}));
        System.out.println(kind((Object) (new char[3])));
        System.out.println(kind((Object) new long[2][3]));
        System.out.println(kind((Object[]) new String[1]));
        System.out.println(kind((Object) new String[] {"a"}));
        System.out.println(kind((Object[]) new Integer[][] {{1}}));
        Object o = (Object) new short[1];
        System.out.println(o.getClass().getSimpleName());
        Cloneable c = (Cloneable) new double[1];
        Serializable s = (Serializable) new boolean[] {true};
        System.out.println(c.getClass().getSimpleName() + " " + s.getClass().getSimpleName());
        boolean flag = args.length == 0;
        System.out.println(kind((Object) (flag ? new float[1] : new float[2])));
    }
}
