package other;

public class Other {
    public static Private getPrivate() {
        return new Private();
    }

    private static class Private {}
}
