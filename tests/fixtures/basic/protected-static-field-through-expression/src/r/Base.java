package r;

public class Base {
    protected static String text = "a";
    protected static int count = 1;
    protected static long wide = 3;

    public static String show() {
        return text + " " + count + " " + wide;
    }
}
