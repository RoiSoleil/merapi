package q;

public class Holder {
    private static final String VALUE = "v";
    static final String PKG = "p";

    private static String hidden() {
        return VALUE + PKG;
    }
}
