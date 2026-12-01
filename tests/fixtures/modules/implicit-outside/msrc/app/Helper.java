package app;

public class Helper {
    public static String name() {
        return Helper.class.getModule().isNamed() ? "named" : "unnamed";
    }
}
