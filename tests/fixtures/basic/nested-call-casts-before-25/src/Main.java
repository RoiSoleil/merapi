public class Main {
    @SuppressWarnings("unchecked")
    static <T> T cast(Object o) {
        return (T) o;
    }

    static <T> T id(T t) {
        return t;
    }

    static <X, T> T second(X x, T t) {
        return t;
    }

    static <T> void two(T a, T b) {
    }

    static void run(String name, Runnable body) {
        try {
            body.run();
            System.out.println(name + " ok");
        } catch (ClassCastException e) {
            System.out.println(name + " ClassCastException");
        }
    }

    public static void main(String[] args) {
        run("one", () -> id(second(Main.<String>cast(1), 1)));
        run("first", () -> two(second(Main.<String>cast(1), 1), second(id("r"), 1)));
        run("last", () -> two(second(id("r"), 1), second(Main.<String>cast(1), 1)));
    }
}
