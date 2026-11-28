public class Lib {
    @Deprecated(forRemoval = false, since = "true")
    public static void notRemoved() {}

    @Deprecated(since = "9", forRemoval = true)
    public static void removed() {}

    @Deprecated(forRemoval = /* true */ false)
    public static void commented() {}
}
