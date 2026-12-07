public class Tb {
    static String a(int x) {
        return STR."""
            one \{x}
        	two \{STR."""
                inner \{x}
                """}
            """;
    }
    static String b(int x) {
        return STR."""
            fine \{x}
            """;
    }
}
