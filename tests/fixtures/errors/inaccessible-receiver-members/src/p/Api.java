package p;

class Hidden {
    public String name = "hidden";

    public String hi() {
        return "hi";
    }

    protected String prot() {
        return "prot";
    }
}

public class Api extends Hidden {
    public static Hidden make() {
        return new Api();
    }

    public static Hidden[] many() {
        return new Hidden[] {new Api()};
    }
}
