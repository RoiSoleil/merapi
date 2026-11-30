package q;

public abstract class Base {
    private static final String LOG = "base-private";
    static final String PKG = "base-package";

    public static String peek() {
        return LOG + " " + PKG;
    }
}
