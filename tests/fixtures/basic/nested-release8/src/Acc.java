public class Acc {
    private int x = 1;
    private static String s = "s";
    private int twice(int v) { return v * 2; }
    private static int sq(int v) { return v * v; }
    class Inner {
        private int y;
        Inner() { }
        int f() {
            x = x + 1;
            x++;
            ++x;
            x = x + 3;
            s = s + "!";
            return twice(x) + sq(2) + y;
        }
    }
    int g() {
        Inner i = new Inner();
        i.y = 5;
        return i.f() + i.y;
    }
    public static void main(String[] args) {
        System.out.println(new Acc().g() + " " + s);
    }
}
