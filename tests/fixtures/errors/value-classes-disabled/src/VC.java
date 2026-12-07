public class VC {
    value record Pt(int x, int y) {}
    static value class Box {
        final int v;
        String s = "a";
        Box(int v) { this.v = v; }
        int v() { return v; }
    }
    static abstract value class Shape {}
    public static void main(String[] args) {
        Box b = new Box(3);
        Pt p = new Pt(1, 2);
        System.out.println(b.v() + " " + p + " " + (p == new Pt(1, 2)) + " " + b.s);
    }
}
