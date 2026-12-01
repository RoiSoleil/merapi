package p;

import java.util.List;

class Hidden {
    public String f = "f";
    public static String S = "s";
    private String secret = "secret";

    public String m() {
        return "m";
    }

    private String priv() {
        return "priv";
    }
}

public class Api extends Hidden {
    public static List<? extends Hidden> l() {
        return List.of(new Api());
    }

    public static Hidden[] hiddenArray() {
        return new Hidden[] {new Api()};
    }

    public static Hidden make() {
        return new Api();
    }
}
