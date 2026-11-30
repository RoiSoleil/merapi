package q;

public class Holder {
    private static String hidden() {
        return "hidden";
    }

    static String pkg() {
        return "pkg";
    }

    private static String twice() {
        return "private";
    }

    public static final String SHARED = "holder";

    public class Inner {
    }

    public static class Nested {
    }

    public interface Iface {
    }
}
