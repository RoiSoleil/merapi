public interface Greeter {
    String PREFIX = "Hello, ";
    String name();
    default String greet() {
        return PREFIX + name() + suffix();
    }
    static String suffix() {
        return "!";
    }
}
