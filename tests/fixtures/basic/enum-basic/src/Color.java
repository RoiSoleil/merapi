public enum Color {
    RED(1), GREEN(2) {
        int code() { return 20; }
    }, BLUE;
    private final int v;
    Color(int v) { this.v = v; }
    Color() { this(0); }
    int code() { return v; }
    static int sw(Color c) {
        switch (c) {
            case RED: return 1;
            case GREEN: return 2;
            default: return 3;
        }
    }
    public static void main(String[] args) {
        for (Color c : values()) System.out.println(c + " " + c.ordinal() + " " + c.code() + " " + sw(c) + " " + valueOf(c.name()));
    }
}
