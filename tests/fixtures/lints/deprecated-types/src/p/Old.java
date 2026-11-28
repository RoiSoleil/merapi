package p;

@Deprecated
public class Old {
    public static int count;

    public static void touch() {
    }

    public static class Nested {
    }

    @Deprecated(forRemoval = true)
    public static class Doomed {
    }
}
