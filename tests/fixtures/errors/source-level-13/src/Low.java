import module java.base;

public class Low {
    static int a(int i, Object o) {
        int k = switch (i) {
            case 1, 2 -> 3;
            default -> 4;
        };
        String t = """
            text
            """;
        if (o instanceof String s) {
            k += s.length() + t.length();
        }
        int m = switch (k) {
            case 5 -> 6;
            default -> 7;
        };
        return k + m;
    }
}
