import module java.base;

public class Main {
    static class Base {
        final int v;
        Base(int v) { this.v = v; }
    }

    static class Sub extends Base {
        final String name;
        Sub(int v, String name) {
            if (v < 0) {
                throw new IllegalArgumentException("negative");
            }
            String n = name.trim();
            this.name = n;
            super(v * 2);
        }
        Sub(String s) {
            int parsed = Integer.parseInt(s);
            this(parsed, "p" + parsed);
        }
    }

    static String block() {
        String text = """
            Hello,
              "World" \
            continued
            tab\there\s
            """;
        return text;
    }

    public static void main(String[] args) {
        Sub s = new Sub("21");
        System.out.println(s.v + " " + s.name);
        List<String> l = new ArrayList<>(List.of("b", "a"));
        Collections.sort(l);
        System.out.println(l);
        System.out.print(block());
        try {
            new Sub(-1, "x");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
