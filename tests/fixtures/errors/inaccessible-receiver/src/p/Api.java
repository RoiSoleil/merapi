package p;

class Hidden {
    public String hi() {
        return "hi";
    }

    public static String shi() {
        return "shi";
    }
}

public class Api extends Hidden {
    public static Hidden make() {
        return new Api();
    }
}
