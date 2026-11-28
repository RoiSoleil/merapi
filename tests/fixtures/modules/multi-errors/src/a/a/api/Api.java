package a.api;

public class Api {
    public static String hello() {
        return "hello from " + Api.class.getModule().getName();
    }
}
