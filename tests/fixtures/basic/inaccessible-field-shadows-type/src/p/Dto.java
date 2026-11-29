package p;

public class Dto {
    private String Statement = "field";
    int Item = 3;
    public static int Open = 4;

    public String field() {
        return Statement + Item;
    }

    public static class Statement {
        public static String kind = "type";

        public static Statement make() {
            return new Statement();
        }
    }

    public static class Item {
        public static String kind = "item";
    }

    public static class Open {
        public static String kind = "open";
    }
}
