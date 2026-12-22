package q;

public class Shelter {
    protected static class Hidden {
        public static String field = "protected field";

        public static String method() {
            return "protected method";
        }
    }

    public static class Shown extends Hidden {
    }
}
