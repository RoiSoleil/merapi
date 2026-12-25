class Main {
    static final boolean DEBUG = false;

    static int nested(Color a, Color b) {
        if (DEBUG) {
            switch (a) { case BLUE: return 0; }
        }
        return switch (a) {
            case RED -> switch (b) { case BLUE -> 1; default -> 2; };
            default -> 3;
        };
    }

    static int lambda(Color c) {
        java.util.function.IntSupplier s = () -> switch (c) { case GREEN -> 4; default -> 5; };
        switch (c) { case RED: return 6; }
        return s.getAsInt();
    }

    public static void main(String[] args) {
        for (Color a : Color.values()) {
            for (Color b : Color.values()) System.out.print(nested(a, b) + " ");
            System.out.println(lambda(a));
        }
    }
}
